//! Session-scoped local Designer preview. HTTP serves a frozen build, never workspace files.

use crate::{Result, error, read, workspace::linked};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    num::NonZeroU16,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    Message, WebSocket,
    handshake::{
        machine::TryParse,
        server::{Request, create_response, write_response},
    },
    http::HeaderValue,
    protocol::{Role, WebSocketConfig},
};
use uuid::Uuid;

const PROTOCOL: &str = "owhmi.preview.v1";
const WORKERS: usize = 8;
const MAX_HEADER: usize = 16 * 1024;
const MAX_SNAPSHOT: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewRequest {
    kind: String,
    base_revision: Value,
}

struct Session {
    host: String,
    connect_sources: String,
    origin: String,
    credential: String,
    assets: BTreeMap<String, String>,
    snapshot: Box<dyn Fn() -> Result<Value> + Send + Sync>,
}

pub(super) fn preview_gateway_port(endpoint: &str) -> Result<NonZeroU16> {
    // Reconstruct the policy from a canonical port. Never place raw user input in a header.
    if let Some(value) = endpoint.strip_prefix("ws://127.0.0.1:")
        && let Ok(port) = value.parse::<NonZeroU16>()
        && port.to_string() == value
    {
        return Ok(port);
    }
    Err(error(
        "preview_gateway",
        "",
        "Expected ws://127.0.0.1:PORT with a port from 1 to 65535",
    ))
}

fn load_assets(designer: &Path) -> Result<BTreeMap<String, String>> {
    for directory in [designer.to_path_buf(), designer.join("assets")] {
        if !fs::symlink_metadata(directory)
            .is_ok_and(|metadata| metadata.is_dir() && !linked(&metadata))
        {
            return Err(error("designer", "", "Expected a built Designer directory"));
        }
    }
    let index = read(&designer.join("index.html"), "index.html").map_err(|_| {
        error(
            "designer",
            "index.html",
            "Missing or unreadable Designer index",
        )
    })?;
    let mut assets = BTreeMap::new();
    let mut total = index.len();
    // Vite's browser build references its entry points as quoted absolute paths.
    for url in index.split(['"', '\'']) {
        let Some(name) = url.strip_prefix("/assets/") else {
            continue;
        };
        if !name.ends_with(".css") && !name.ends_with(".js") {
            continue;
        }
        if !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        {
            return Err(error("designer", "", "Invalid Designer asset path"));
        }
        if assets.contains_key(url) {
            continue;
        }
        let body = read(&designer.join("assets").join(name), name)
            .map_err(|_| error("designer", name, "Missing or unreadable Designer asset"))?;
        total += body.len();
        if assets.len() >= 64 || total > 16 * 1024 * 1024 {
            return Err(error(
                "designer",
                "",
                "Designer assets exceed preview limits",
            ));
        }
        assets.insert(url.to_owned(), body);
    }
    if !assets.keys().any(|url| url.ends_with(".js")) {
        return Err(error(
            "designer",
            "index.html",
            "Missing Designer JavaScript entry",
        ));
    }
    assets.insert("/".to_owned(), index);
    Ok(assets)
}

// A per-operation timeout alone would allow a slow sender to hold a worker indefinitely.
struct Connection {
    socket: TcpStream,
    deadline: Instant,
}

impl Connection {
    fn remaining(&self) -> io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| io::ErrorKind::TimedOut.into())
    }

    fn request(&mut self) -> io::Result<Option<Request>> {
        let mut bytes = [0_u8; MAX_HEADER];
        let mut used = 0;
        while used < bytes.len() {
            let count = self.read(&mut bytes[used..])?;
            if count == 0 {
                break;
            }
            let start = used.saturating_sub(3);
            used += count;
            let data = &bytes[..used];
            if !data[start..].windows(4).any(|window| window == b"\r\n\r\n") {
                continue;
            }
            if let Ok(Some((size, request))) = Request::try_parse(data)
                && size == used
                && request.uri().authority().is_none()
                && request.uri().scheme().is_none()
                && !data
                    .split(|byte| *byte == b'\n')
                    .next()
                    .is_some_and(|line| line.contains(&b'#'))
                && !request.headers().contains_key("transfer-encoding")
                && !request.headers().contains_key("content-length")
                && request
                    .headers()
                    .keys()
                    .all(|name| request.headers().get_all(name).iter().nth(1).is_none())
            {
                return Ok(Some(request));
            }
            break;
        }
        Ok(None)
    }

    fn respond(
        &mut self,
        connect_sources: &str,
        status: &str,
        mime: &str,
        body: &str,
    ) -> io::Result<()> {
        write!(
            self,
            "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\n\
            Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
            X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
            Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
            img-src data:; connect-src {connect_sources}; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n",
            body.len()
        )?;
        self.write_all(body.as_bytes())
    }
}

impl Read for Connection {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.remaining()?))?;
        self.socket.read(bytes)
    }
}

impl Write for Connection {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.remaining()?))?;
        self.socket.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

impl Session {
    fn handle(&self, mut stream: Connection) -> io::Result<()> {
        let Some(request) = stream.request()? else {
            return stream.respond(&self.connect_sources, "400 Bad Request", "text/plain", "");
        };
        let headers = request.headers();
        let origin = headers.get("origin");
        if !headers
            .get("host")
            .is_some_and(|host| host == self.host.as_str())
            || origin.is_some_and(|value| value != self.origin.as_str())
        {
            return stream.respond(&self.connect_sources, "403 Forbidden", "text/plain", "");
        }
        let path = request
            .uri()
            .path_and_query()
            .map_or("", |path| path.as_str());
        if path == "/workspace" {
            let mut protocols = headers
                .get("sec-websocket-protocol")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .split(',')
                .map(str::trim);
            if origin.is_none()
                || protocols.next() != Some(PROTOCOL)
                || protocols.next() != Some(self.credential.as_str())
                || protocols.next().is_some()
            {
                return stream.respond(&self.connect_sources, "403 Forbidden", "text/plain", "");
            }
            let Ok(mut response) = create_response(&request) else {
                return stream.respond(&self.connect_sources, "400 Bad Request", "text/plain", "");
            };
            response
                .headers_mut()
                .insert("sec-websocket-protocol", HeaderValue::from_static(PROTOCOL));
            response
                .headers_mut()
                .insert("cache-control", HeaderValue::from_static("no-store"));
            write_response(&mut stream, &response).map_err(io::Error::other)?;
            return self.preview(stream);
        }
        let key = if path == "/?preview&workspace" {
            "/"
        } else {
            path
        };
        let Some(body) = self.assets.get(key) else {
            return stream.respond(&self.connect_sources, "404 Not Found", "text/plain", "");
        };
        let mime = if key == "/" {
            "text/html"
        } else if key.ends_with(".js") {
            "text/javascript"
        } else {
            "text/css"
        };
        stream.respond(&self.connect_sources, "200 OK", mime, body)
    }

    fn preview(&self, stream: Connection) -> io::Result<()> {
        let config = WebSocketConfig::default()
            .read_buffer_size(4096)
            .max_message_size(Some(1024))
            .max_frame_size(Some(1024));
        let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(config));
        if let Ok(Message::Text(text)) = socket.read()
            && let Ok(request) = serde_json::from_str::<PreviewRequest>(&text)
            && request.kind == "workspace.preview"
            && (request.base_revision.is_null()
                || request.base_revision.as_str().is_some_and(|revision| {
                    revision.len() == 43
                        && revision
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                }))
        {
            let mut preview = (self.snapshot)().unwrap_or_else(|diagnostic| diagnostic);
            if preview.to_string().len() > MAX_SNAPSHOT {
                preview = error("size", "", "Preview exceeds 1 MiB");
            }
            let reply = json!({"kind":"workspace.snapshot","base_revision":request.base_revision,"preview":preview});
            socket
                .send(Message::text(reply.to_string()))
                .map_err(io::Error::other)?;
        }
        socket.close(None).map_err(io::Error::other)
    }
}

/// Serve a trusted Designer build and isolated read-only previews for this process's lifetime.
pub(super) fn serve(
    designer: &Path,
    preview_gateway: Option<NonZeroU16>,
    snapshot: impl Fn() -> Result<Value> + Sync + Send + 'static,
) -> Result<Value> {
    let assets = load_assets(designer)?;
    let failure = |reason: io::Error| error("serve", "", reason);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failure)?;
    let host = listener.local_addr().map_err(failure)?.to_string();
    let origin = format!("http://{host}");
    let connect_sources = match preview_gateway {
        Some(port) => format!("ws://{host} ws://127.0.0.1:{port}/preview"),
        None => format!("ws://{host}"),
    };
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let url = format!("{origin}/?preview&workspace#{token}");
    let session = Arc::new(Session {
        host,
        connect_sources,
        origin,
        credential: format!("session.{token}"),
        assets,
        snapshot: Box::new(snapshot),
    });
    let (sender, receiver) = mpsc::sync_channel(WORKERS);
    let receiver = Arc::new(Mutex::new(receiver));
    for _ in 0..WORKERS {
        let receiver = Arc::clone(&receiver);
        let session = Arc::clone(&session);
        thread::Builder::new()
            .spawn(move || {
                loop {
                    let Ok(queue) = receiver.lock() else { return };
                    let result = queue.recv();
                    drop(queue);
                    let Ok(stream) = result else { return };
                    let _ = session.handle(stream);
                }
            })
            .map_err(failure)?;
    }
    let ready = json!({"schema_version":1,"ok":true,"url":url});
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{ready}")
        .and_then(|()| stdout.flush())
        .map_err(failure)?;
    drop(stdout);
    loop {
        let (socket, _) = listener.accept().map_err(failure)?;
        let connection = Connection {
            socket,
            deadline: Instant::now() + Duration::from_secs(10),
        };
        if let Err(mpsc::TrySendError::Disconnected(_)) = sender.try_send(connection) {
            return Err(error("serve", "", "Preview workers unavailable"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designer_requires_a_readable_javascript_entry() {
        let build = tempfile::tempdir().unwrap();
        let root = build.path();
        fs::create_dir(root.join("assets")).unwrap();
        fs::write(root.join("index.html"), "<html></html>").unwrap();
        assert_eq!(load_assets(root).unwrap_err()["code"], "designer");
        fs::write(
            root.join("index.html"),
            r#"<script src="/assets/app.js"></script>"#,
        )
        .unwrap();
        assert_eq!(load_assets(root).unwrap_err()["code"], "designer");
        fs::write(root.join("assets/app.js"), "export {};").unwrap();
        assert_eq!(load_assets(root).unwrap().len(), 2);
    }
}
