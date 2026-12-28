import assert from "node:assert/strict";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

const project = "shared-pilot";
const action = "machine.start";
const alarm = "request-latched";

type Decision = { request_id: string; action: string; reason: string; outcome: "accepted" | "rejected" };

export function verifyRoleChange(work: string, username: string, expected: object) {
  const audit = new DatabaseSync(join(work, "data", "openwebhmi-audit.sqlite"), { readOnly: true, timeout: 5000 });
  try {
    const change = audit.prepare("SELECT payload FROM audit_log WHERE kind='UserAdmin' ORDER BY id DESC LIMIT 1").get();
    const record = JSON.parse(String(change?.payload));
    assert.equal(record.actor, "admin");
    assert.equal(record.target_user, username);
    assert.deepEqual(record.action, expected);
  } finally {
    audit.close();
  }
}

export function verifyEvidence(work: string, occurrenceId: string, winner: string): Decision[] {
  const actors = ["operator", "peer"];
  const decisions: Decision[] = [];
  assert(actors.includes(winner));
  const audit = new DatabaseSync(join(work, "data", "openwebhmi-audit.sqlite"), { readOnly: true, timeout: 5000 });
  try {
    // The two requests may interleave. Each must have exactly one complete audit trail.
    const rows = audit.prepare("SELECT user, payload FROM audit_log WHERE kind='MachineCommand' ORDER BY id").all();
    assert.equal(rows.length, 6);
    for (const actor of actors) {
      const events = rows.filter(row => row.user === actor).map(row => JSON.parse(String(row.payload)));
      assert.equal(events.length, 3, actor);
      const request_id = events[0].request_id;
      assert(typeof request_id === "string" && request_id.length > 0);
      const base = { type: "MachineCommand", project_id: project, view_id: "home", action, request_id };
      const accepted = actor === winner;
      const reason = events[2].reason;
      if (accepted) assert.equal(reason, "accepted");
      else assert(["equipment_busy", "stale_offer"].includes(reason));
      const decision: Decision = { request_id, action, reason, outcome: accepted ? "accepted" : "rejected" };
      assert.deepEqual(events, [
        { ...base, stage: "request", reason: "received" },
        {
          ...base, stage: "authorization", reason: "allowed",
          ...(accepted ? { dispatch_intent: { requested: null, unit: null } } : {}),
        },
        { ...base, stage: "result", reason, decision },
      ]);
      decisions.push(decision);
    }
    assert.notEqual(decisions[0].request_id, decisions[1].request_id);
  } finally {
    audit.close();
  }

  assert(occurrenceId);
  const journal = new DatabaseSync(join(work, "data", "openwebhmi-alarms.sqlite"), { readOnly: true, timeout: 5000 });
  try {
    const rows = journal.prepare(
      "SELECT project_id, alarm_id, occurrence_id, from_state, to_state, who, ts_ms FROM alarm_journal ORDER BY rowid",
    ).all();
    assert.deepEqual(rows.map(row => [row.project_id, row.alarm_id, row.occurrence_id, row.from_state, row.to_state, row.who]), [
      [project, alarm, occurrenceId, "clear", "active", null],
      [project, alarm, occurrenceId, "active", "acked", "operator"],
    ]);
    const saved = journal.prepare("SELECT project_id, alarm_id, occurrence_id, terminal, event FROM alarm_occurrences").all();
    assert.equal(saved.length, 1);
    const { event, ...identity } = saved[0];
    assert.deepEqual(identity, { project_id: project, alarm_id: alarm, occurrence_id: occurrenceId, terminal: 0 });
    const snapshot = JSON.parse(String(event));
    assert.equal(snapshot.occurrence_id, occurrenceId);
    assert.equal(snapshot.alarm_id, alarm);
    assert.equal(snapshot.state, "acked");
    assert.equal(snapshot.who, "operator");
    assert.equal(snapshot.activated_at_ms, rows[0].ts_ms);
    assert.equal(snapshot.acknowledged_at_ms, rows[1].ts_ms);
    assert.equal(snapshot.cleared_at_ms, null);
  } finally {
    journal.close();
  }
  return decisions;
}
