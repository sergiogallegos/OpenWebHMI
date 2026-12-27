//! One-shot authenticated authoring requests over the gateway's WebSocket protocol.

use crate::{Result, error};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    Error as WebSocketError, HandshakeError, Message, WebSocket, client_tls_with_config, http::Uri,
    protocol::WebSocketConfig, stream::MaybeTlsStream,
};

const TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_LIMIT: usize = 1024 * 1024;
const REPLY_LIMIT: usize = 4 * REQUEST_LIMIT;

fn invalid_url() -> Value {
    error(
        "gateway_url",
        "",
        "Set OWHMI_GATEWAY to WSS or numeric loopback WS without credentials, query or fragment",
    )
}

fn authentication() -> Value {
    error(
        "gateway_auth",
        "",
        "Check the gateway session, credentials and project permissions",
    )
}

fn connection() -> Value {
    error(
        "gateway_connect",
        "",
        "Gateway connection failed. Check the address, certificate and availability",
    )
}

fn invalid_reply() -> Value {
    error(
        "gateway_reply",
        "",
        "No valid gateway reply. Verify the current revision before retrying",
    )
}

/// Normalize an offline endpoint using the same restrictions as a live connection.
pub(super) fn parse_endpoint(raw: &str) -> Result<String> {
    // Reject URL user info and fragments before parsing, since Uri can discard them.
    if raw.len() > 2048 || raw.contains(['@', '?', '#', '\\', '%']) || !raw.is_ascii() {
        return Err(invalid_url());
    }
    let uri: Uri = raw.parse().map_err(|_| invalid_url())?;
    let host = uri.host().ok_or_else(invalid_url)?;
    let scheme = uri.scheme_str().ok_or_else(invalid_url)?;
    let port = uri.port_u16();
    let authority = match port {
        Some(0) => return Err(invalid_url()),
        Some(number) => format!("{host}:{number}"),
        None => host.to_owned(),
    };
    if host.is_empty() || uri.authority().map(|value| value.as_str()) != Some(authority.as_str()) {
        return Err(invalid_url());
    }
    match scheme {
        "ws" if matches!(host, "127.0.0.1" | "[::1]") && port.is_some() && uri.path() == "/" => {}
        "wss" if rustls::pki_types::ServerName::try_from(host).is_ok() => {}
        _ => return Err(invalid_url()),
    }
    Ok(format!(
        "{scheme}://{}{}",
        authority.to_ascii_lowercase(),
        uri.path()
    ))
}

/// Return the credential-free endpoint used for checking an existing revision pin.
pub(super) fn endpoint() -> Result<String> {
    parse_endpoint(&env::var("OWHMI_GATEWAY").map_err(|_| invalid_url())?)
}

fn checked_token(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 4096
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._~-".contains(&byte))
    {
        return Err(authentication());
    }
    Ok(value)
}

// Bound the whole exchange, including fragmented frames and control traffic.
struct Transport {
    socket: TcpStream,
    deadline: Instant,
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

impl Read for Transport {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.socket
            .set_read_timeout(Some(remaining(self.deadline)?))?;
        self.socket.read(bytes)
    }
}

impl Write for Transport {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket
            .set_write_timeout(Some(remaining(self.deadline)?))?;
        self.socket.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

type Socket = WebSocket<MaybeTlsStream<Transport>>;

fn open(url: String) -> Result<Socket> {
    let deadline = Instant::now() + TIMEOUT;
    // OS name resolution and platform certificate loading have no std timeout.
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .spawn(move || {
            let _ = sender.send(handshake(&url, deadline));
        })
        .map_err(|_| connection())?;
    receiver
        .recv_timeout(remaining(deadline).map_err(|_| connection())?)
        .map_err(|_| connection())?
}

fn handshake(url: &str, deadline: Instant) -> Result<Socket> {
    let uri: Uri = url.parse().map_err(|_| invalid_url())?;
    let host = uri.host().ok_or_else(invalid_url)?.trim_matches(['[', ']']);
    let address = (host, uri.port_u16().unwrap_or(443))
        .to_socket_addrs()
        .map_err(|_| connection())?
        .next()
        .ok_or_else(connection)?;
    let socket =
        TcpStream::connect_timeout(&address, remaining(deadline).map_err(|_| connection())?)
            .map_err(|_| connection())?;
    if uri.scheme_str() == Some("wss") && rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(REPLY_LIMIT))
        .max_frame_size(Some(REPLY_LIMIT));
    // Unlike connect(), a handshake over a supplied stream never follows redirects.
    let (socket, _) =
        client_tls_with_config(uri, Transport { socket, deadline }, Some(config), None).map_err(
            |reason| match reason {
                HandshakeError::Failure(WebSocketError::Http(response))
                    if matches!(response.status().as_u16(), 401 | 403) =>
                {
                    authentication()
                }
                _ => connection(),
            },
        )?;
    Ok(socket)
}

/// Gateway session with a separate credential-free endpoint for local evidence.
pub(super) struct Gateway {
    endpoint: String,
    socket: Socket,
}

impl Gateway {
    pub(super) fn connect() -> Result<Self> {
        let endpoint = endpoint()?;
        let token = match env::var("OWHMI_TOKEN") {
            Ok(value) => value,
            Err(env::VarError::NotUnicode(_)) => return Err(authentication()),
            Err(env::VarError::NotPresent) => {
                let username = env::var("OWHMI_USER").map_err(|_| authentication())?;
                let password = env::var("OWHMI_PASSWORD").map_err(|_| authentication())?;
                if username.is_empty() || password.is_empty() {
                    return Err(authentication());
                }
                let mut login = Self {
                    socket: open(endpoint.clone())?,
                    endpoint: endpoint.clone(),
                };
                let reply = login.request(
                    json!({"kind":"auth.login","username":username,"password":password}),
                )?;
                if reply["kind"] != "auth.result" || !reply["error"].is_null() {
                    return Err(authentication());
                }
                reply["session_token"]
                    .as_str()
                    .ok_or_else(authentication)?
                    .to_owned()
            }
        };
        let socket = open(format!("{endpoint}?token={}", checked_token(&token)?))?;
        Ok(Self { endpoint, socket })
    }

    pub(super) fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub(super) fn request(&mut self, request: Value) -> Result<Value> {
        let text = request.to_string();
        if text.len() > REQUEST_LIMIT {
            return Err(error(
                "gateway_request",
                "",
                "Gateway request exceeds 1 MiB",
            ));
        }
        let transport = match self.socket.get_mut() {
            MaybeTlsStream::Plain(socket) => socket,
            MaybeTlsStream::Rustls(stream) => &mut stream.sock,
            _ => return Err(connection()),
        };
        transport.deadline = Instant::now() + TIMEOUT;
        self.socket
            .send(Message::text(text))
            .map_err(|_| invalid_reply())?;
        let frame = loop {
            match self.socket.read() {
                Ok(Message::Text(frame)) => break frame,
                // Tungstenite answers pings on the next read. Control frames never reset the deadline.
                Ok(Message::Ping(_) | Message::Pong(_)) => continue,
                _ => return Err(invalid_reply()),
            }
        };
        let reply: Value = serde_json::from_str(&frame).map_err(|_| invalid_reply())?;
        match reply["kind"].as_str() {
            Some("error")
                if matches!(
                    reply["code"].as_str(),
                    Some("auth.required" | "auth.forbidden" | "auth.login")
                ) =>
            {
                Err(authentication())
            }
            Some("error") | None => Err(invalid_reply()),
            Some(_) => Ok(reply),
        }
    }
}

#[cfg(test)]
mod tls_tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use rustls::{
        AlertDescription, ServerConfig, ServerConnection, StreamOwned,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    };
    use std::{fs, net::TcpListener, process::Command, sync::Arc};

    // Public P-256 test fixtures, valid 2020–2090. The three leaf certificates
    // use one test-only key. Neither issuing CA private key was retained.
    const ROOT: &str = "-----BEGIN CERTIFICATE-----
MIIBVDCB+6ADAgECAggZw8b7Pd4ShzAKBggqhkjOPQQDAjAdMRswGQYDVQQDExJP
cGVuV2ViSE1JIFRlc3QgQ0EwIBcNMjAwMTAxMDAwMDAwWhgPMjA5MDAxMDEwMDAw
MDBaMB0xGzAZBgNVBAMTEk9wZW5XZWJITUkgVGVzdCBDQTBZMBMGByqGSM49AgEG
CCqGSM49AwEHA0IABP7mPZ3ewMTUe6crb7O2GGsaVbQ3RNqPfGD46szkC1r+Tq12
B8MG55Bk4HrJ+izRI21tpuhR1SYAyPLOCyKg+36jIzAhMA8GA1UdEwEB/wQFMAMB
Af8wDgYDVR0PAQH/BAQDAgIEMAoGCCqGSM49BAMCA0gAMEUCIDp2gRMnyakuNEF0
n9khsU3tg8WsUd+6WyYv16WN3L9ZAiEAksAFwJujRdpN4m66WR0/FCMjS/6c2qQh
vZb9QwYtz+E=
-----END CERTIFICATE-----
";
    const SERVER_KEY: &str = concat!(
        "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgu8WFHLqURZEatj4morlgTkNWf0OU",
        "LrYU4shgXze+rsKhRANCAARugKHAR6d6bChLi9G9ZeCfgjSmDX4jME/QxNvOF60BMsXBRUhOWnVt",
        "cMwXmFvZ93wCuNXL5CDue2U6H4n5xWUH",
    );
    const MATCHING: &str = concat!(
        "MIIBXjCCAQSgAwIBAgIBATAKBggqhkjOPQQDAjAdMRswGQYDVQQDExJPcGVuV2ViSE1JIFRlc3Qg",
        "Q0EwIBcNMjAwMTAxMDAwMDAwWhgPMjA5MDAxMDEwMDAwMDBaMB8xHTAbBgNVBAMTFE9wZW5XZWJI",
        "TUkgVGVzdCBQZWVyMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEboChwEenemwoS4vRvWXgn4I0",
        "pg1+IzBP0MTbzhetATLFwUVITlp1bXDMF5hb2fd8ArjVy+Qg7ntlOh+J+cVlB6MxMC8wDwYDVR0R",
        "BAgwBocEfwAAATAMBgNVHRMBAf8EAjAAMA4GA1UdDwEB/wQEAwIHgDAKBggqhkjOPQQDAgNIADBF",
        "AiEAy9H8gKYlPF2Iu232yr3O2CRotOuGENJQFoAzjoaWLlsCIFErfVMKF+IGoUNEW+j0EKyEqCfM",
        "p5Jwv1hbjTFa2PYn",
    );
    const WRONG_ADDRESS: &str = concat!(
        "MIIBXTCCAQSgAwIBAgIBAjAKBggqhkjOPQQDAjAdMRswGQYDVQQDExJPcGVuV2ViSE1JIFRlc3Qg",
        "Q0EwIBcNMjAwMTAxMDAwMDAwWhgPMjA5MDAxMDEwMDAwMDBaMB8xHTAbBgNVBAMTFE9wZW5XZWJI",
        "TUkgVGVzdCBQZWVyMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEboChwEenemwoS4vRvWXgn4I0",
        "pg1+IzBP0MTbzhetATLFwUVITlp1bXDMF5hb2fd8ArjVy+Qg7ntlOh+J+cVlB6MxMC8wDwYDVR0R",
        "BAgwBocEfwAAAjAMBgNVHRMBAf8EAjAAMA4GA1UdDwEB/wQEAwIHgDAKBggqhkjOPQQDAgNHADBE",
        "AiAatOGyKkQhuduFHB0nf5EaAIVegJpeU/nYNbwJYhGfRAIgGLPpDNyF0vOlB4syM9Qe14FODd7A",
        "XPZRhSGrQEUxeXY=",
    );
    const WRONG_ISSUER: &str = concat!(
        "MIIBXTCCAQOgAwIBAgIBAzAKBggqhkjOPQQDAjAcMRowGAYDVQQDExFVbnRydXN0ZWQgVGVzdCBD",
        "QTAgFw0yMDAxMDEwMDAwMDBaGA8yMDkwMDEwMTAwMDAwMFowHzEdMBsGA1UEAxMUT3BlbldlYkhN",
        "SSBUZXN0IFBlZXIwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAARugKHAR6d6bChLi9G9ZeCfgjSm",
        "DX4jME/QxNvOF60BMsXBRUhOWnVtcMwXmFvZ93wCuNXL5CDue2U6H4n5xWUHozEwLzAPBgNVHREE",
        "CDAGhwR/AAABMAwGA1UdEwEB/wQCMAAwDgYDVR0PAQH/BAQDAgeAMAoGCCqGSM49BAMCA0gAMEUC",
        "IQDRGvMe5FZMVfbSSuxrT75dpBUyMgdR8fqmYY8F7LZxCwIgGWFuj7Obib90wwCOxE2Kw1/tlrAq",
        "UNQDcTqS/cdIQPQ=",
    );

    fn serve(listener: TcpListener, leaf: &str, expected: Option<AlertDescription>) {
        let config = ServerConfig::builder_with_provider(
            rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(STANDARD.decode(leaf).unwrap())],
            PrivatePkcs8KeyDer::from(STANDARD.decode(SERVER_KEY).unwrap()).into(),
        )
        .unwrap();
        let mut server = ServerConnection::new(Arc::new(config)).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        stream.set_write_timeout(Some(TIMEOUT)).unwrap();
        let result = server.complete_io(&mut stream);
        if let Some(alert) = expected {
            let error = result.unwrap_err();
            // Some clients close before flushing the fatal alert. Require a
            // ClientHello and rejection before any WebSocket upgrade.
            assert!(server.negotiated_cipher_suite().is_some(), "{error:?}");
            assert!(server.is_handshaking());
            if !matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
            ) {
                assert_eq!(
                    error
                        .get_ref()
                        .and_then(|cause| cause.downcast_ref::<rustls::Error>()),
                    Some(&rustls::Error::AlertReceived(alert))
                );
            }
            return;
        }
        result.unwrap();
        let mut peer = tungstenite::accept(StreamOwned::new(server, stream)).unwrap();
        let load: Value = serde_json::from_str(&peer.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(load, json!({"kind":"project.load","project_id":"demo"}));
        let snapshot = json!({
            "kind":"project.snapshot","version":3,"project":{
                "id":"demo","schema_version":1,"version":3,"scripts":[],
                "views":[{"id":"home","title":"Home","schema_version":1,
                    "root":{"kind":"Label","id":"pressure","props":{"text":"Pressure"},"children":[],"bindings":[]}}]
            }
        });
        peer.send(Message::text(snapshot.to_string())).unwrap();
        let review: Value =
            serde_json::from_str(&peer.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(review["kind"], "project.revision");
        assert_eq!(review["action"], "review");
        let reply = json!({"kind":"project.revision_result","request_id":review["request_id"],
            "project_id":"demo","error":null,
            "state":{"version":3,"generation":1,"managed":false,"draft":null,"previous":null}});
        peer.send(Message::text(reply.to_string())).unwrap();
    }

    #[test]
    fn pull_checks_certificate_chain_and_ip_address() {
        const CHILD: &str = "OWHMI_TEST_TLS_CHILD";
        // Native root discovery uses process-wide environment settings. Run the
        // unmodified CLI entry point in isolation so other tests retain normal trust.
        if let Ok(mode) = env::var(CHILD) {
            assert!(endpoint().unwrap().starts_with("wss://127.0.0.1:"));
            assert_eq!(env::var("OWHMI_TOKEN").unwrap(), "test-session");
            let result =
                crate::run(&["project", "pull", "demo", "--out", "draft.json"].map(String::from));
            if mode == "accepted" {
                assert_eq!(result.unwrap()["version"], 3);
            } else {
                assert_eq!(result.unwrap_err()["code"], "gateway_connect");
            }
            return;
        }
        for (leaf, alert) in [
            (MATCHING, None),
            (WRONG_ISSUER, Some(AlertDescription::UnknownCA)),
            (WRONG_ADDRESS, Some(AlertDescription::BadCertificate)),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let root = folder.path().join("ca.pem");
            fs::write(&root, ROOT).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let url = format!("wss://{address}/screens");
            let server_listener = listener.try_clone().unwrap();
            let peer = thread::spawn(move || serve(server_listener, leaf, alert));
            let mut command = Command::new(env::current_exe().unwrap());
            command.env_clear();
            #[cfg(windows)]
            command.env("SystemRoot", env::var_os("SystemRoot").unwrap());
            let output = command
                .current_dir(folder.path())
                .args([
                    "--exact",
                    "gateway::tls_tests::pull_checks_certificate_chain_and_ip_address",
                ])
                .env("SSL_CERT_FILE", root)
                .env("OWHMI_GATEWAY", &url)
                .env("OWHMI_TOKEN", "test-session")
                .env(
                    CHILD,
                    if alert.is_some() {
                        "rejected"
                    } else {
                        "accepted"
                    },
                )
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            // If connection setup ever fails before reaching the listener, unblock
            // accept so the missing ClientHello fails the test instead of hanging it.
            drop(TcpStream::connect(address));
            peer.join().unwrap();
            let draft = folder.path().join("draft.json");
            if alert.is_some() {
                assert!(!draft.exists());
            } else {
                let contents = fs::read_to_string(draft).unwrap();
                assert!(!contents.contains("test-session"));
                assert_eq!(
                    serde_json::from_str::<Value>(&contents).unwrap()["gateway"],
                    url
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn failed_handshake(response: String) -> Value {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("ws://{}/?token=private", listener.local_addr().unwrap());
        let peer = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut header = Vec::new();
            let mut byte = [0u8; 1];
            while !header.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).unwrap();
                header.push(byte[0]);
            }
            socket.write_all(response.as_bytes()).unwrap();
        });
        let Err(reason) = open(endpoint) else {
            panic!("rejected handshake unexpectedly succeeded")
        };
        assert!(!reason.to_string().contains("private"));
        peer.join().unwrap();
        reason
    }

    #[test]
    fn unauthorized_upgrade_reports_only_a_safe_auth_error() {
        for code in [401, 403] {
            let reason = failed_handshake(format!(
                "HTTP/1.1 {code} Forbidden\r\nContent-Length: 7\r\n\r\nprivate"
            ));
            assert_eq!(reason["code"], "gateway_auth");
        }
    }

    #[test]
    fn gateway_redirects_are_refused_without_contacting_the_destination() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let location = format!("ws://{}/redirected", target.local_addr().unwrap());
        let reason = failed_handshake(format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n"
        ));
        assert_eq!(reason["code"], "gateway_connect");
        target.set_nonblocking(true).unwrap();
        assert_eq!(
            target.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn control_frames_do_not_consume_the_json_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
        let peer = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let mut remote = tungstenite::accept(socket).unwrap();
            remote.read().unwrap();
            remote.send(Message::Pong(Default::default())).unwrap();
            remote.send(Message::text(r#"{"kind":"pong"}"#)).unwrap();
        });
        let mut client = Gateway {
            socket: open(endpoint.clone()).unwrap(),
            endpoint,
        };
        let reply = client.request(json!({"kind":"ping"}));
        peer.join().unwrap();
        assert_eq!(reply.unwrap()["kind"], "pong");
    }

    #[test]
    fn server_error_text_and_query_never_reach_diagnostics() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
        let peer = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let mut remote = tungstenite::accept(socket).unwrap();
            assert_eq!(
                remote.read().unwrap().into_text().unwrap(),
                r#"{"kind":"project.load"}"#
            );
            remote
                .send(Message::text(
                    r#"{"kind":"error","code":"auth.forbidden","message":"token=secret"}"#,
                ))
                .unwrap();
        });
        let mut client = Gateway {
            socket: open(format!("{endpoint}?token=secret")).unwrap(),
            endpoint,
        };
        assert!(!client.endpoint().contains("secret"));
        let oversized = client
            .request(json!({"kind":"x".repeat(REQUEST_LIMIT)}))
            .unwrap_err();
        assert_eq!(oversized["code"], "gateway_request");
        let reason = client.request(json!({"kind":"project.load"})).unwrap_err();
        assert_eq!(reason["code"], "gateway_auth");
        assert!(!reason.to_string().contains("secret"));
        peer.join().unwrap();
    }

    #[test]
    fn endpoints_reject_ambient_credentials_and_nonlocal_plaintext() {
        for raw in [
            "ws://localhost:8080",
            "ws://192.0.2.1:8080/",
            "ws://127.0.0.1",
            "ws://[::1]:0/",
            "wss://bad:99999/",
            "wss://bad:/",
            "wss://bad:xyz/",
            "wss://secret@host/",
            "wss://host/?token=secret",
            "wss://host/#secret",
            "https://host/",
            "wss://host\\secret",
        ] {
            let reason = parse_endpoint(raw).unwrap_err();
            assert_eq!(reason["code"], "gateway_url");
            assert!(!reason.to_string().contains("secret"));
        }
        for (raw, expected) in [
            ("ws://127.0.0.1:8080", "ws://127.0.0.1:8080/"),
            ("ws://[::1]:8080/", "ws://[::1]:8080/"),
            ("wss://Plant.Example:443/Hmi", "wss://plant.example:443/Hmi"),
            ("wss://plant.example", "wss://plant.example/"),
        ] {
            assert_eq!(parse_endpoint(raw).unwrap(), expected);
        }
    }

    #[test]
    fn query_token_cannot_inject_fields_or_headers() {
        assert!(checked_token("signed.part_-1.signature").is_ok());
        for invalid in [
            "",
            "secret&other=true",
            "secret?",
            "secret#",
            "secret\r\n",
            "secret%26",
            &"x".repeat(4097),
        ] {
            let reason = checked_token(invalid).unwrap_err();
            assert_eq!(reason["code"], "gateway_auth");
            assert!(!reason.to_string().contains("secret"));
        }
    }
}
