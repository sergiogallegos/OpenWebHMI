import { describe, expect, it } from "vitest";
import { defaultScriptSource, systemStubs } from "../lib/systemStubs";

describe("systemStubs", () => {
  it("locks the exposed scripting completion surface", () => {
    expect(systemStubs).toMatchInlineSnapshot(`
      [
        {
          "documentation": "Read a tag snapshot from the gateway. Returns None when no value exists.",
          "insertText": "system.tag.read("\${1:path}")",
          "label": "system.tag.read",
        },
        {
          "documentation": "Use mem/name for a gateway memory tag or driver/address for a queued device write. Unknown drivers and bare names raise RuntimeError. Check feedback after enqueue.",
          "insertText": "system.tag.write("\${1:driver/address}", \${2:value})",
          "label": "system.tag.write",
        },
        {
          "documentation": "Return current gateway time in Unix epoch milliseconds.",
          "insertText": "system.util.now()",
          "label": "system.util.now",
        },
        {
          "documentation": "Write an INFO log entry with the current script id attached.",
          "insertText": "system.util.log("\${1:message}")",
          "label": "system.util.log",
        },
        {
          "documentation": "Register a handler that runs when a tag changes.",
          "insertText": "@system.on_tag_change("\${1:tag/path}")
      def \${2:handler}(tag):
          \${3:pass}",
          "label": "system.on_tag_change",
        },
        {
          "documentation": "Read up to 100 matching records, newest first. Requires a project database read grant.",
          "insertText": "system.db.query("\${1:connection}", "\${2:table}", \${3:{}}, limit=50)",
          "label": "system.db.query",
        },
        {
          "documentation": "Insert 1 to 32 complete records atomically. Requires a project database write grant.",
          "insertText": "system.db.insert("\${1:connection}", "\${2:table}", [\${3:{}}])",
          "label": "system.db.insert",
        },
      ]
    `);
  });

  it("creates a starter script", () => {
    expect(defaultScriptSource("a/b")).toContain('@system.on_tag_change("a/b")');
  });
});
