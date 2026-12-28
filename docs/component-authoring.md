# Build and transfer a pressure badge

The [PressureBadge source package](../packages/component-library/src/extensions/pressure-badge)
is a worked example for the TypeScript component SDK. Designer and Runtime
share one React definition and one stylesheet. The badge displays kPa,
shows quality as text and hides readings when a bound value is missing,
bad, stale or uncertain. It has no events or write path.

## Try the included package

In Designer on localhost or HTTPS, choose **Preview project** and open
[pressure-badge.owhmi](../examples/authoring/pressure-badge.owhmi) with
**Preview JSON**. Check **Header pressure**, **320.0 kPa** and **Good**.
Compare the value with the Header row under Simulated inputs. The sample
uses fixed values. It never connects to a controller.

For manual authoring, use a disposable authenticated project. Select a
Container in the existing view editor, choose **Add child → PressureBadge**,
set **Label**, and bind **value** to a numeric tag in kPa. Save and reopen
the view. Editing the label preserves the component ID, package version,
static value and binding. A static value applies only without a binding.
Use the [Designer checklist](../apps/designer/README.md) for the paired
Runtime check. A widget export containing a badge includes its build identity.

## Author the same node in source

The [pump specification](../examples/authoring/pressure-badge.json) opts in
with `"pressure_badge": {"version":"1.0.0","label":"Header pressure"}`.
The generator binds it to `pressure_binding`, which must be
`header/pressure`. Omitting the badge keeps the existing pump layout and
revision. Regenerate from the specification when editing generated projects.

A regular editable view accepts the following child.

```json
{
  "id": "pressure",
  "kind": "PressureBadge",
  "props": { "packageVersion": "1.0.0", "label": "Header pressure" },
  "bindings": [
    { "prop": "value", "source": { "kind": "tag", "path": "header/pressure" } }
  ],
  "children": []
}
```

Use a trimmed label of 1–48 characters without control characters. An
optional static `value` must be a finite number. Use at most one tag binding
on `value`. Unknown properties, incompatible versions and child nodes
produce an alert. A missing component or invalid badge does not subscribe
to the hidden subtree. A view names the package version. The widget and
simulation transfer formats additionally pin the artifact. Keep the same
reviewed browser build on both sides of a gateway deployment.

## Inspect and rehearse offline

Run these PowerShell commands from a checkout with the Rust toolchain.

```powershell
cargo build --locked -p openwebhmi-cli
$cli = './target/debug/owhmi.exe'
$source = 'packages/component-library/src/extensions/pressure-badge'
& $cli component inspect $source
$catalog = & $cli project catalog | ConvertFrom-Json
$catalog.extensions.PressureBadge
$catalog.pump_schema.properties.pressure_badge
$work = New-Item -ItemType Directory -Path "target/badge-$([guid]::NewGuid())"
& $cli project init "$work/project" --pump examples/authoring/pressure-badge.json
& $cli project validate "$work/project"
& $cli package export "$work/project" --out "$work/demo.owhmi"
& $cli package import "$work/demo.owhmi" --out "$work/copy"
& $cli target init "$work/bench" --name Demo --capacity-bytes 4000000
& $cli target preflight "$work/bench" "$work/demo.owhmi"
```

Check the identity under `requirements.extensions.PressureBadge` in the
package manifest. The reference project revision is
`R2j-eOGGC5d0vBu9znPwgxJjy8gOYoOvRTVO3HLiXis`.
The package carries the declaration, generated view and identity file.
It carries no executable component code. A missing target entry or changed
artifact fails preflight. Older target profiles can still use projects
without this extension. Use a fresh matching simulation target for the badge.
Follow the [reviewed installation and rollback procedure](offline-packages.md)
only after reviewing the preflight result.

## Build and install trusted source

Component code runs with browser application privileges. Review the TSX,
imports, CSS and build scripts before building. Structural validation and
hashes cannot establish trust. The repository includes the reviewed lock
so routine project inspection requires neither Node nor a package download.

1. Start with the [component definition](../packages/component-library/src/extensions/pressure-badge/PressureBadge.tsx),
   [manifest](../packages/component-library/src/extensions/pressure-badge/manifest.json)
   and scoped CSS. Use `ComponentDefinition` from the shared library. Declare
   the kind, package version, engine and renderer versions, entry, assets,
   CSS scope, properties, bindings and events. Keep the kind and ID stable.
2. Register the reviewed component statically in `registry.ts`, expose its
   public helpers through `index.ts` and add its [catalog metadata](graphics-catalog.md).
   The example build checks a closed manifest contract in `component.mts`.
   Adding another kind requires corresponding validation, CLI inventory,
   transfer checks and paired tests in source. There is no dynamic loader.
3. With the pinned workspace dependencies installed, run
   `pnpm --filter @openwebhmi/component-library component:build`.
   Inspect the output in `packages/component-library/dist/extensions/pressure-badge`.
   Review the emitted JavaScript, CSS and manifest against the source.
4. Explicitly install the reviewed identity with
   `pnpm --filter @openwebhmi/component-library component:install REVIEWED_ARTIFACT_SHA256`.
   Replace the last argument with the reviewed digest. This updates
   `src/extensions/pressure-badge/identity.json` for the static build.
   The included 1.0.0 artifact is `YfLZmjB43Ub_Pdrn9OAPKyujAtDyEBj52sVnw5aQJAY`.
   Bump the component version and review affected drafts and fixtures
   before distributing a changed implementation.
5. Run `pnpm -r build`, `pnpm -r typecheck`, `pnpm -r test`, then rebuild
   the CLI and rerun the offline checks. Ship the paired browser bundles
   together. Neither validation nor passive preview installs a package.

The source and artifact digests each hash three files in order, starting with the manifest,
entry and CSS. Normalize CRLF to LF, hash each UTF-8 file with SHA-256,
concatenate its unpadded base64url digests, then hash and encode that string
the same way. The entry is TSX for source and emitted JS for the artifact.
The digest identifies the component build separately from the full app
bundle. `component inspect` compares local source with the CLI's installed
identity. A standard component-library build also checks the emitted artifact.
