# PackML Carton Cell agent guide

## Start with this prompt

> Use this OpenWebHMI packaging kit in a fresh workspace. Check the files and open the offline simulation. Compare a good carton with a missing seal, exercise Hold and Unhold, and explain the state and counter changes. Return a screenshot, test results, any gaps and a requirements brief. Leave TwinCAT, PLCs, routes and gateway configuration unchanged.

## Offline workflow

1. Read README.md and inspect the files before running code. In the extracted ZIP, verify SHA256SUMS against the extracted paths. Preserve the license, source and legal folders.
2. Run `node packml_ads.ts --check` in this directory with Node 24. Expect 21 read-only status mappings. This check does not establish a live ADS connection.
3. Open the extracted `index.html` or use the [browser simulation](https://openwebhmi.com/packml/). For source edits, open the matching OpenWebHMI checkout, run `pnpm install --frozen-lockfile`, then `pnpm --dir apps/runtime-web exec vite --host 127.0.0.1`. Open `/packml.html` at the printed address without a gateway query.
4. In Execute select Hold, verify Held, then Unhold. Record the counts at Complete. Reset to Idle, select Missing seal, start and follow the carton through discharge. Confirm one new reject. Restore the seal, reset and start again to check the accepted count.
5. Capture the result, any missing checks and the exact project revision. Explain that browser commands affect only local simulation state. Keep the proposed controller, tag list and acceptance evidence separate from the UI source.

## Connected monitoring

Only proceed on explicit authorization for the identified, isolated simulation. Follow the README prerequisites and backup steps. Preserve the existing target if any prerequisite is uncertain. The ADS Viewer is read-only. Never use a write to test a connection. Keep credentials, boot projects and machine-specific routes out of the project. Report the protocol signature, heartbeat and observed counts separately from browser results.
