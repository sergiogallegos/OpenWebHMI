---
id: CODEX-EX
title: Native Siemens S7 after the five v1 driver targets
owner: codex
phase: 5
status: open
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
---

# CODEX-EX — Native Siemens S7 after the five v1 driver targets

## Brief

### Goal

Add direct Siemens S7 connectivity after Rockwell, OPC UA, Modbus, MQTT and ADS. Keep this post-v1 extension outside the five-driver commitment. See the [delivery plan](../../planning/first-run-and-drivers.md).

### Required behavior

- Define supported CPU families, firmware, access permissions, address types and protocol variants from evidence. Document unsupported combinations and distinguish native S7 from OPC UA.
- Review an appropriate Rust implementation and dependency licenses. Integrate through the shared driver API and supervisor using a real protocol peer. Default commissioning to read-only.
- Provide mapping examples, status and quality feedback, reconnect behavior, documentation and a Designer smoke step.

### Acceptance and validation

Test typed reads, bad addresses, denied access, transport loss, recovery and independent subscriptions in CI. Require authorized hardware evidence per claimed family. No write support claims without separate authorization and tests.

## Codex log

### 2026-12-20 21:25  codex [GPT-6]

Planned at maintainer request. Implementation and validation are pending.

## Claude review

## Verdict
