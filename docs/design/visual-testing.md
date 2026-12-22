# Compact station visual tests

Run these checks from the repository root on Windows with the pinned Node and pnpm versions, Python 3.12, and Chrome installed. The test browser uses a temporary profile and ephemeral loopback ports. It serves the compiled offline inspection simulation, without loading a gateway or contacting a PLC.

```powershell
pnpm install --frozen-lockfile
python scripts/check_station_design.py
pnpm --dir apps/runtime-web build:cell
node scripts/test_station_visuals.ts
```

Set `STATION_CHROME` to the absolute path of a Chromium executable if Chrome is outside the standard Program Files location. The checked-in references were captured on Windows with Chromium headless shell 151.0.7922.34. A restricted local environment can use `STATION_SINGLE_PROCESS=1` with that shell. The Windows CI job uses the runner's Chrome installation and logs the browser version. Font metrics, scrollbars and text rasterization differ across platforms. Compare Windows captures before attributing a difference to a design change.

## Coverage

[The viewport fixture](../../apps/runtime-web/tests/station.html) checks the Compact Overview in light and dark themes while running, stopped and faulted. It exercises 320 × 568, 360 × 640, 390 × 844, 700 × 750, 768 × 1024, 844 × 390, 1024 × 600, 1024 × 768, 1280 × 800, 1366 × 768 and 1920 × 1080. Open `/tests/station.html?mode=dark` on the local runtime Vite server for a manual layout check.

The test measures the station header, navigation and command buttons against a 48 × 48 CSS pixel minimum. It checks label clipping, horizontal overflow, overlap, available work area and distinct operating state colors and icons. Full HD also checks equal command sizes, Compact rail dimensions, type sizes, the shared font token, branding and Overview height. The simulation includes a seventh scenario button. An operator still needs to verify reach, gloves and viewing angle on the actual panel.

[The runner](../../scripts/test_station_visuals.ts) captures six PNGs at device scale 1 with a fixed UTC clock, paused simulation intervals and reduced motion. It waits for rendered controls and loaded fonts. It compares decoded RGB pixels in the browser against these references.

| Viewport and state | Light | Dark |
| --- | --- | --- |
| 1920 × 1080 running | [Full HD](../../apps/runtime-web/tests/station/light-1920-running.png) | [Full HD](../../apps/runtime-web/tests/station/dark-1920-running.png) |
| 768 × 1024 stopped | [Tablet](../../apps/runtime-web/tests/station/light-768-stopped.png) | [Tablet](../../apps/runtime-web/tests/station/dark-768-stopped.png) |
| 390 × 844 faulted | [Phone](../../apps/runtime-web/tests/station/light-390-alarm.png) | [Phone](../../apps/runtime-web/tests/station/dark-390-alarm.png) |

A pixel counts as changed when any RGB channel differs by more than 24 out of 255. More than 0.5% changed pixels in any screenshot fails the check. Smaller local changes can fall below this tolerance, so the layout and state checks run independently. Size mismatches and missing baselines also fail.

## Review a change

1. Rebuild the demo before testing. Inspect failing captures and the red pixel masks under `apps/runtime-web/build/station-diffs/` or the CI artifact `station-diffs`. Compare old and new screens at the same zoom.
2. Check the design guide, tokens, icon, button and text dimensions. Correct unexpected differences at their source. Verify the browser version and fonts if the entire page differs.
3. For an intentional change, run `node scripts/test_station_visuals.ts --update` locally. This replaces all six references. Review the PNG changes alongside the implementation. CI disallows replacement.
4. Run the comparison without `--update` three times. Each run should produce consistent results. The independent Python design check runs on Linux and screenshot comparisons run on Windows.
