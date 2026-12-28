# Build from the extracted Windows evaluation kit so UI and gateway share a revision.
FROM rust:1.100.0-bookworm AS builder
RUN apt-get update && apt-get install -y --no-install-recommends cmake unzip
WORKDIR /build
COPY source.zip BUILD.txt ./
RUN unzip -q source.zip && \
    OPENWEBHMI_BUILD_COMMIT="$(awk '/^Source revision / {print $3}' BUILD.txt)" \
    cargo build --locked -p openwebhmi-gateway --bin openwebhmi-gateway

FROM debian:bookworm-slim
RUN mkdir /data && chown 10001:10001 /data && chmod 700 /data
COPY --from=builder /build/target/debug/openwebhmi-gateway /usr/local/bin/openwebhmi-gateway
COPY legal/ /opt/openwebhmi/legal/
COPY source.zip BUILD.txt /opt/openwebhmi/
USER 10001:10001
VOLUME ["/data"]
STOPSIGNAL SIGINT
ENTRYPOINT ["/usr/local/bin/openwebhmi-gateway", "--portable", "--data-dir", "/data"]
