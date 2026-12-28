/** Build the reviewed, statically registered PressureBadge package. */
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync, lstatSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";

const source = "src/extensions/pressure-badge";
const built = "dist/extensions/pressure-badge";
const read = (file: string) => {
  const info = lstatSync(file);
  if (!info.isFile() || info.size > 1_048_576) throw new Error("Invalid component file " + file);
  return readFileSync(file, "utf8").replaceAll("\r\n", "\n");
};
const hash = (text: string) => createHash("sha256").update(text).digest("base64url");
const manifestText = read(source + "/manifest.json");
const manifest = JSON.parse(manifestText);
const renderer = JSON.parse(read("package.json")).version;
const contract = {
  schema_version: 1, kind: "PressureBadge", version: "1.0.0",
  engine_version: "0.0.1", renderer_version: renderer,
  entry: "PressureBadge.tsx", assets: ["styles.css"], style_scope: "owh-pressure-badge",
  props: {
    packageVersion: { const: "1.0.0" },
    label: { type: "string", minLength: 1, maxLength: 48 },
    value: { type: "number" }
  },
  required: ["packageVersion", "label"], bindings: [{ prop: "value", source: "tag" }], events: []
};
if (!isDeepStrictEqual(manifest, contract)) throw new Error("Incompatible PressureBadge manifest. Review the version, assets and property contract.");
const css = read(source + "/styles.css");
if (!css.includes("." + manifest.style_scope)) throw new Error("Missing PressureBadge style scope");
const fingerprint = (entry: string) => hash(hash(manifestText) + hash(entry) + hash(css));
const identity = {
  kind: manifest.kind, version: manifest.version,
  engine_version: manifest.engine_version, renderer_version: renderer,
  source_sha256: fingerprint(read(source + "/" + manifest.entry)),
  artifact_sha256: fingerprint(read(built + "/PressureBadge.js"))
};
const encoded = JSON.stringify(identity, null, 2) + "\n";
const [action, reviewed, ...extra] = process.argv.slice(2);
if (action === "install") {
  if (reviewed !== identity.artifact_sha256 || extra.length) throw new Error("Supply the reviewed artifact_sha256 from component:build");
  writeFileSync(source + "/identity.json", encoded);
} else if (action === "check") {
  if (!isDeepStrictEqual(JSON.parse(read(source + "/identity.json")), identity)) {
    throw new Error("PressureBadge differs from its installed identity. Review the component build before installing.");
  }
} else if (action !== "build") {
  throw new Error("Expected build, install or check");
}
writeFileSync(built + "/styles.css", css);
writeFileSync(built + "/manifest.json", manifestText);
writeFileSync(built + "/identity.json", encoded);
console.log(encoded);
