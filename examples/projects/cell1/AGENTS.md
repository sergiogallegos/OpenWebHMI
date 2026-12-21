# Cell 1 assembly demo

## One prompt

> Read this folder's AGENTS.md and README.md. Set up the Cell 1 assembly demo in a fresh private workspace. Verify the kit and the 59-signal loopback fixture, start the local Viewer session, and give me the URL, private sign-in file location and shutdown steps. Explain the optional Studio 5000 bench handoff. Do not contact hardware, download logic, issue commands or publish anything.

## Agent workflow

1. Locate this folder by its start.ts, project.toml and Cell1.ACD. For the ZIP, keep the whole extracted folder together. Its parent index.html runs the separate offline inspection simulation. No gateway connection is available from that page.
2. Inspect the kit before running code. Use a matching OpenWebHMI checkout or clone https://github.com/sergiogallegos/OpenWebHMI into a new directory. Read its AGENTS.md. Compare the launcher, policy, simulation and project files with examples/projects/cell1. Verify each ZIP file listed in SHA256SUMS and the ACD digest in README.md. A checksum inside a ZIP alone does not authenticate the source. Resolve any mismatch before continuing. Never copy backups, credentials or workstation files into the repository.
3. From the source root check .node-version, packageManager in package.json, rust-toolchain.toml and Python 3.11+. Run `pnpm install --frozen-lockfile`, `cargo build --locked -p openwebhmi-gateway -p sim-rockwell`, `python scripts/test_rockwell_cell.py` and `node scripts/verify_rockwell_cell.ts --assembly`. The last check must observe 59 good, unavailable and recovered signals. Record failures accurately.
4. From that same root run `node "<absolute path to this folder>/start.ts" --check` and then the same command without flags. Use loopback only. Report the printed URL and sign-in file path privately. Never print its contents, tokens or passwords. Keep the session running until the user stops it with Ctrl+C. The loopback snapshot is static. Do not describe it as a cycling PLC.
5. For the optional hardware path, give the controls engineer the README checklist. Require a separately authorized isolated 5069-L330ERM bench with no field equipment, a verified backup and rollback plan, Studio 5000 v37, matching firmware and approved target. The engineer performs any controller download. Never infer approval from the setup prompt. Start with Viewer and reconcile live feedback before any separately approved Operator test. Stop on an unexpected identity, route, quality or command result. No production deployment.
