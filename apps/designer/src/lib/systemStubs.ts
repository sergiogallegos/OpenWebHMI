/** Python scripting stubs surfaced in Monaco completion. */
export const systemStubs = [
  {
    label: "system.tag.read",
    insertText: 'system.tag.read("${1:path}")',
    documentation: "Read a tag snapshot from the gateway. Returns None when no value exists.",
  },
  {
    label: "system.tag.write",
    insertText: 'system.tag.write("${1:driver/address}", ${2:value})',
    documentation: "Use mem/name for a gateway memory tag or driver/address for a queued device write. Unknown drivers and bare names raise RuntimeError. Check feedback after enqueue.",
  },
  {
    label: "system.util.now",
    insertText: "system.util.now()",
    documentation: "Return current gateway time in Unix epoch milliseconds.",
  },
  {
    label: "system.util.log",
    insertText: 'system.util.log("${1:message}")',
    documentation: "Write an INFO log entry with the current script id attached.",
  },
  {
    label: "system.on_tag_change",
    insertText:
      '@system.on_tag_change("${1:tag/path}")\ndef ${2:handler}(tag):\n    ${3:pass}',
    documentation: "Register a handler that runs when a tag changes.",
  },
  {
    label: "system.db.query",
    insertText: 'system.db.query("${1:connection}", "${2:table}", ${3:{}}, limit=50)',
    documentation: "Read up to 100 matching records, newest first. Requires a project database read grant.",
  },
  {
    label: "system.db.insert",
    insertText: 'system.db.insert("${1:connection}", "${2:table}", [${3:{}}])',
    documentation: "Insert 1 to 32 complete records atomically. Requires a project database write grant.",
  },
] as const;

/** Starter script used when creating a new script from the designer. */
export function defaultScriptSource(tagPath = "rockwell-1/Pressure"): string {
  return `import system


@system.on_tag_change("${tagPath}")
def on_change(tag):
    system.util.log("tag changed")
`;
}
