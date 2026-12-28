# Portable simulation on Linux

This is an unverified build recipe for a Linux x86-64 host with a local browser,
Docker Engine, host networking and an unused loopback port 8080. It uses the
same source revision and browser files as the extracted Windows kit. Build on a
connected machine with access to container registries and the locked Cargo
dependencies. The evaluation host needs only the resulting image, the browser
files and a container engine. No PLC or device access is needed.

## Build and transfer

In a freshly extracted kit directory, build the image and export it for offline use.
Keep the ZIP and its checksum alongside the image for the browser, source and notices.

```sh
docker build -t openwebhmi-portable:local .
docker save -o openwebhmi-portable.tar openwebhmi-portable:local
sha256sum openwebhmi-portable.tar > openwebhmi-portable.tar.sha256
```

On the destination, verify checksums against a trusted copy before loading the image.
Set and export `OPENWEBHMI_AUDIT_HMAC_KEY` from a private secret store in
the launching shell. Use a random 64-character hexadecimal key. Reuse it
for the same data volume and its backups. Keep it out of the Docker image
and restrict access to the container configuration.

```sh
sha256sum -c openwebhmi-portable.tar.sha256
docker load -i openwebhmi-portable.tar
docker volume create openwebhmi-portable-data
docker run --rm -it --name openwebhmi-portable --network host --log-driver none \
  --env OPENWEBHMI_AUDIT_HMAC_KEY \
  --mount type=volume,src=openwebhmi-portable-data,dst=/data \
  openwebhmi-portable:local
```

Host networking lets the browser on this Linux host reach the gateway's loopback
listener. Do not expose the port externally. The gateway runs as UID and GID
10001. Its first password appears on the attached console. Save it privately,
open index.html on the same host and sign in as admin. Open cell/index.html for
the independent inspection simulation. Press Ctrl+C to stop. Reuse the same
named volume for restarts. Back up the entire stopped volume before changing
versions and keep the previous image for rollback.

If startup reports **audit hash chain broken**, check that the exported key
matches the original key for this volume. Retry with the original key. If the
error persists, preserve the stopped volume for investigation before restoring
a trusted backup. Never enter the audit key in the browser.

Before distributing an image, test a cycle, persistence, port conflict and
rollback offline. Generate the Linux dependency and base-image notices separately.
The kit's dependency inventory describes the Windows build.
