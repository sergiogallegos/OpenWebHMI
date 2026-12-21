# Cell 1 Assembly · OPC UA handoff

One prompt for an extracted kit

> Read opcua/AGENTS.md. Stage the OPC UA demo offline in a fresh private folder, verify all 53 mappings and give me the bench handoff. Do not connect to equipment, trust certificates, download logic, change settings or write tags.

1. Read README.md here. Verify every SHA256SUMS entry if packaged. Use Python 3.11+ and run `python prepare.py <new-private-directory>` from this folder. Keep the loopback default. No OPC UA simulator is supplied.
2. Parse project.toml with tomllib and Cell1_OPCUA.L5X with ElementTree. Compare the 53 unique string NodeIds after removing the namespace prefix with the controller Tags/Tag names marked OpcUaAccess="Read Only". Check ExternalAccess, the six machine pages, signed encryption and explicit certificate verification. Confirm there are no Cmd_ tags, command bindings or command policy.
3. Report the staged path, results, build prerequisites, clock limitation and engineer handoff in README.md. Distinguish offline checks from live observations. Keep secrets out of output.
4. Only with explicit separate authorization for a prepared isolated controller, follow README.md with the engineer's endpoint and namespace in a fresh workspace. Leave controller downloads and port configuration to the authorized engineer. Require independent certificate confirmation before trust. Use Viewer, verify changing values and report the local URL, quality and timing limitations. Never issue test writes or downgrade security.
