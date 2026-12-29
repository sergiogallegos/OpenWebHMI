# Rio Claro — Municipal utility desk

**TRAINING • SYNTHETIC DATA**. Drinking water and wastewater are independent teaching facilities. There is no field control, real equipment, water safety or permit assessment.

## Investigate W11

Extract the ZIP. Open index.html or index.html#investigate for the paused 50-second comparison. Open Lift. Compare the last received 45 L/s discharge with independently updated 77 L/s at Headworks. LIFT sequence 29 is 21 seconds old. The readings cannot establish failure or loss. Step ten seconds to Recovering and one more for Fresh. The wet well returns to 12 m³ at 140 s and equalization holds an extra 3.2 m³.

![Lift investigation](screenshots/rio-process.png)

Choose Training and compare W01 with W02. At 37 s Lift02 requests a start. W01 proves at 40 s. W02 lacks proof and activates a discrepancy at 43 s. Acknowledgment does not restore proof. History can pin one run before selecting another. The 12 offline traces stop at 180 seconds. Pages share a clock. Reload resets preview history. Export the session notes first. Observe the other cases using the named Training buttons.

## Local gateway

From the matching checkout use Node 24, Python 3.11+ and the pinned Rust toolchain. Replace KIT with the extracted path.

    cargo build --locked -p openwebhmi-gateway
    python KIT/rio_claro_sim.py --check
    node KIT/gateway.ts --check
    node KIT/gateway.ts

The launcher starts the supplied W11 Python fixture on a private ephemeral loopback port, prints a temporary Viewer sign-in and removes temporary gateway data on Ctrl+C. The simulator owns the clock. No fallback data or instructor controls in connected mode. Use the standalone Python --serve mode only for independent tests. Its default loopback port is 15027.

The 139 zero-based FC03 words use unit 1 and unsigned 16-bit values. Divide raw by divisor. Only 0 and 1 are valid Boolean values. The gateway historian and native Designer instruments show raw words. The Runtime station displays engineering units and 23 local calculations. The session rejects mixed poll stamps, masks invalid channels, timestamps sequence advances against elapsed browser time and requires two advances after a gap. Source sequence is independent of receipt time. The simulator-only FC04 mirror is unused. Native gateway alarms monitor three validity words. Other incident rules are session observations. Only offline Operator preview can acknowledge or annotate them.

Storage change uses current volume minus first good volume. The table and session history preserve gaps. One L/s over one second is 0.001 m³. Distribution demand and wash draw are separate. Reuse excludes internal return. Motor kWh integrates prior monitored kW divided by 3,600 per second. Intensity requires complete matched positive volume. Partial totals stay separate. The session retains 1,801 samples and 5,000 events. Sequences wrap at 65,536. Polls are not synchronized PLC timestamps.

## Editable source and proposed bench

Edit the twelve schema 1 native tab trees in views/overview.json with Designer. Keep tab IDs stable. The Runtime station adds process graphics, historian lanes and local evidence tools. The JSON fixture owns mappings. The CSV proposes %MW offsets for an isolated, blank Modicon M580 training worksheet. Confirm firmware, unit, word representation, access and actual Control Expert export independently. No PLC download, address or hardware testing is supplied. Do not repoint the local launcher at equipment.

From the checkout root with matching source files in place, regenerate and verify with

    python examples/projects/rio-claro/generate.py
    python scripts/test_rio.py
    pnpm --dir apps/runtime-web exec vitest run src/rio
    pnpm --dir apps/website run demo
    node scripts/check_station_preview.ts rio KIT/index.html
    node scripts/check_kit_viewer.ts KIT "Rio Claro"
