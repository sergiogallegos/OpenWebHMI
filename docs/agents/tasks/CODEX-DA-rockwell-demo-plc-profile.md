---
id: CODEX-DA
title: Generic Rockwell demo PLC profile, controller package, and hardware proof
owner: codex
phase: 5
status: in-progress
created: 2026-09-01
last-update: 2026-12-21 codex [GPT-6]
---

# CODEX-DA — Rockwell demo PLC profile

## Brief

### Goal

Let the default-bundled manufacturing demo run unchanged against a real
supported Rockwell CompactLogix or ControlLogix controller as well as the
offline deterministic simulator.

### Dependencies

- CODEX-CY demo integration and its protocol-neutral logical tag contract.
- The v1 Rockwell driver hardening and mandatory real-hardware soak gate.
- CODEX-CR command gateway before any demo PLC write is enabled.

### Required behavior

- explicit `Offline Simulation` and `Rockwell Demo PLC` profiles;
- offline is first-run default; switching is role-gated and visibly confirmed;
- generic fictional controller interface and logical-to-Rockwell tag mapping;
- versioned redistributable controller export/package or reproducible import
  instructions after license review;
- configurable controller route/address; no bundled plant IP or credentials;
- supported controller/firmware matrix;
- read and command allowlists, typed writes, audit, PLC permissives, and watchdog;
- bad/stale/disconnected real quality with no automatic simulation fallback;
- equivalent logical behavior across simulator and PLC for the supported demo flow.

### Hardware verification

- download/commission on each claimed controller/firmware pair;
- validate browse, scalar/structured reads used by the demo, guarded writes,
  alarms, count/state/model changes, reconnect, controller restart, and cable pull;
- run the documented endurance test and record update rate, write latency,
  reconnect, resource stability, and known limitations;
- confirm the same HMI views work before and after profile selection.

### Acceptance criteria

- [ ] A clean install runs offline immediately without Rockwell software/hardware.
- [ ] An authorized user can configure and select the real Rockwell profile
      without editing views or manufacturing module definitions.
- [ ] Real connection/tag failures remain visibly failed and never become simulation.
- [x] The tested 5069-L330ERM/A on firmware 37.11 has [recorded hardware evidence](../../../examples/projects/cell1/README.md#physical-bench-results). No other combination is claimed.
- [ ] Controller artifacts and instructions are fictional, license-reviewed,
      redistributable, and contain no customer/reference content.
- [ ] PLC safety/interlocks remain authoritative; OpenWebHMI is supervisory only.

### Out of scope

- Shipping Studio 5000, Rockwell firmware, licensed vendor assets, customer PLC
  programs, plant network configuration, safety logic, or unrestricted PLC writes.
- Claiming support for untested controller/firmware combinations.

## Codex log

### 2026-12-20 17:07  codex [GPT-6]

Added a seven-BOOL wizard fixture and separate 18-signal agent mapping contract, inventory checks, project staging and local verifier. Authenticated loopback reads through the Rockwell driver passed three times for both sets. The expanded view uses real gateway subscriptions and monitoring controls only. Controller programming, commissioning, physical verification and production commands remain open.

### 2026-12-20 17:35  codex [GPT-6]

Added local Configuration for a private 18-tag Rockwell profile and explicit handoff to an authenticated monitor. Checked a browser-exported profile offline and passed four Python tests. Exercised the monitor and return to simulation against a separate staged loopback project in Chrome. No automatic retargeting, physical PLC validation or site deployment.

### 2026-12-21 10:53  codex [GPT-6]

Backed up the isolated bench and downloaded a private v37 demo to a physical 5069-L330ERM/A 37.11. The mixed subscription reproduced CIP 0x1E before the fix. Limiting the demo to four operations per packet passed the [hardware regression](../../rockwell-cell.md#bench-evidence). An authenticated Viewer observed all 18 tags with good quality, 46 distinct totals, both inspection results and a full fault and restart cycle. Controller logic simulates the cell. No physical I/O or HMI writes were exercised. Command validation, disconnect recovery, endurance and a redistributable controller package remain open.

### 2026-12-21 11:25  codex [GPT-6]

Added the separate [Cell 1 station](../../../examples/projects/cell1/README.md) with ACD, L5X, six HMI pages and six named commands. Compiled offline with v37. Chrome exercised Viewer and Operator login and logout. A loopback fixture with forced permissives accepted and read back all six request bits. Fixed a terminal transport loss reported as a partial batch error. Three simulator restarts restored all 59 signals in the same Viewer connection. No additional PLC download, physical command, cable pull, controller restart or endurance run. Distribution review remains open.

### 2026-12-21 12:12  codex [GPT-6]

Uploaded and reopened the previous program, then downloaded Cell1_Assembly on the authorized 5069-L330ERM/A 37.11. Verified 59 signals, six gateway commands with PLC feedback, Chrome login/logout, 24 simulated assemblies and alarms 101 and 202. [Three cable pulls](../../../examples/projects/cell1/README.md#physical-bench-results) recovered on one Viewer connection. About 10.5 s elapsed between last good and unavailable data. No field equipment, controller restart, in-flight request loss or endurance test. Distribution review remains open.

### 2026-12-21 14:01  codex [GPT-6]

Cell 1 functional demo acceptance complete with rust-ethernet-ip 1.2.1. The [bench record](../../../examples/projects/cell1/README.md#physical-bench-results) covers the isolated 5069-L330ERM/A, firmware 37.11, 59 signals, six commands, 24 simulated parts, two fault scenarios and three stopped-state cable pulls. DA remains in progress for controller restart, interrupted requests, the 24-hour hardware run and distribution review. No field equipment was exercised.

### 2026-12-21 14:17  codex [GPT-6]

Built the local website ZIP with an offline browser demo and a separately launched Rockwell assembly kit. The packaged ACD matches the recorded bench digest. The extracted launcher passed three Viewer checks with 59 good static signals. An older debug gateway timed out on simulator restart. With the gateway built after the reconnect fix, three consecutive loopback recoveries passed. The launcher has only been tested on loopback. No new physical trial, distribution approval or publication.

## Claude review

## Verdict

