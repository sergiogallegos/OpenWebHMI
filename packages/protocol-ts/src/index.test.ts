import { describe, expect, it } from "vitest";
import {
  isClientMessage,
  isQuality,
  isServerMessage,
  isTagValue,
  isView,
  isWorkspaceSnapshot,
  type ClientMessage,
  type ServerMessage,
  type View,
} from "./index";

it("keeps local preview frames separate from gateway messages and checks revision shape", () => {
  const frame = {kind:"workspace.snapshot",base_revision:null,preview:{ok:false,message:"Incomplete"}};
  expect(isWorkspaceSnapshot(frame)).toBe(true);
  expect(isWorkspaceSnapshot({...frame,base_revision:"a".repeat(43)})).toBe(true);
  expect(isWorkspaceSnapshot({...frame,base_revision:"bad"})).toBe(false);
  expect(isWorkspaceSnapshot({...frame,preview:null})).toBe(false);
  expect(isServerMessage(frame)).toBe(false);
});

describe("ClientMessage wire form", () => {
  it("serializes tag.subscribe exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "tag.subscribe",
      paths: ["system/sim/sin"],
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"tag.subscribe","paths":["system/sim/sin"]}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes tag.unsubscribe exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "tag.unsubscribe",
      paths: ["a/b", "c/d"],
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"tag.unsubscribe","paths":["a/b","c/d"]}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes tag.write exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "tag.write",
      path: "rockwell-1/Setpoint",
      value: { type: "real", value: 42.5 },
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"tag.write","path":"rockwell-1/Setpoint","value":{"type":"real","value":42.5}}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes auth.login exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "auth.login",
      username: "admin",
      password: "secret",
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"auth.login","username":"admin","password":"secret"}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes alarm.ack exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "alarm.ack",
      alarm_id: "pressure-high",
      note: "checked",
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"alarm.ack","alarm_id":"pressure-high","note":"checked"}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes ping exactly like Rust serde", () => {
    const message: ClientMessage = { kind: "ping" };

    expect(JSON.stringify(message)).toBe('{"kind":"ping"}');
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("checks the base and replacement IDs for guarded screen saves", () => {
    const view = { id: "home", title: "Home", schema_version: 1, root: {
      id: "root", kind: "Container", props: {}, bindings: [], children: [],
    }};
    const request = {kind: "project.save_view", request_id: "v1", project_id: "demo", view, base: view};
    expect(isClientMessage(request)).toBe(true);
    expect(isClientMessage({...request,base:null})).toBe(true);
    expect(isClientMessage({...request,base:{...view,id:"other"}})).toBe(false);
  });
  it("serializes project.save_artifact exactly like Rust serde", () => {
    const rejection = {kind:"project.save_rejected",request_id:"r1",message:"Source changed"};
    expect(isServerMessage(rejection)).toBe(true);
    expect(isServerMessage({...rejection,request_id:null})).toBe(false);
    const message: ClientMessage = {
      kind: "project.save_artifact",
      request_id: "r1",
      project_id: "demo",
      artifact: { kind: "view", id: "home" },
      body: { id: "home" },
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"project.save_artifact","request_id":"r1","project_id":"demo","artifact":{"kind":"view","id":"home"},"body":{"id":"home"}}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes view.open exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "view.open",
      project_id: "demo",
      view_id: "home",
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"view.open","project_id":"demo","view_id":"home"}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes history.read exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "history.read",
      request_id: "r1",
      tag_path: "rockwell-1/Pressure",
      t_start_ms: 10,
      t_end_ms: 20,
      aggregation: "avg",
      max_points: 100,
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"history.read","request_id":"r1","tag_path":"rockwell-1/Pressure","t_start_ms":10,"t_end_ms":20,"aggregation":"avg","max_points":100}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes audit.query exactly like Rust serde", () => {
    const message: ClientMessage = {
      kind: "audit.query",
      request_id: "audit-r1",
      query: {
        from_ts_ms: 10,
        to_ts_ms: null,
        user: "admin",
        kinds: ["AuthLogin"],
        limit: 50,
        offset: 0,
      },
    };

    expect(JSON.stringify(message)).toBe(
      '{"kind":"audit.query","request_id":"audit-r1","query":{"from_ts_ms":10,"to_ts_ms":null,"user":"admin","kinds":["AuthLogin"],"limit":50,"offset":0}}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(message)))).toBe(true);
  });

  it("serializes project export/import exactly like Rust serde", () => {
    const exportMessage: ClientMessage = {
      kind: "project.export",
      request_id: "backup-r1",
      project_id: "demo",
      include_historian: true,
      include_alarm_journal: false,
    };
    expect(JSON.stringify(exportMessage)).toBe(
      '{"kind":"project.export","request_id":"backup-r1","project_id":"demo","include_historian":true,"include_alarm_journal":false}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(exportMessage)))).toBe(true);

    const importMessage: ClientMessage = {
      kind: "project.import",
      request_id: "restore-r1",
      project_id: "demo",
      mode: "replace",
    };
    expect(JSON.stringify(importMessage)).toBe(
      '{"kind":"project.import","request_id":"restore-r1","project_id":"demo","mode":"replace"}',
    );
    expect(isClientMessage(JSON.parse(JSON.stringify(importMessage)))).toBe(true);
  });

  it("serializes tag values and quality exactly like Rust serde", () => {
    expect(JSON.stringify({ type: "real", value: 2.5 })).toBe(
      '{"type":"real","value":2.5}',
    );
    expect(JSON.stringify("good")).toBe('"good"');
  });
});

describe("ServerMessage parsing", () => {
  it("parses tag.update into a typed value", () => {
    const parsed = JSON.parse(
      '{"kind":"tag.update","path":"system/sim/sin","value":{"type":"real","value":0.5},"quality":"good","ts":1714128000000}',
    );

    expect(isServerMessage(parsed)).toBe(true);
    const message = parsed as ServerMessage;
    expect(message.kind).toBe("tag.update");
    expect(isServerMessage({ ...parsed, driver_ts_ms: 1714127999998 })).toBe(true);
    for (const driver_ts_ms of [-1, 0.5, "123", Number.NaN]) {
      expect(isServerMessage({ ...parsed, driver_ts_ms })).toBe(false);
    }
    if (message.kind === "tag.update") {
      expect(message.value).toEqual({ type: "real", value: 0.5 });
    }
  });

  it("parses pong into a typed value", () => {
    const parsed = JSON.parse('{"kind":"pong"}');

    expect(isServerMessage(parsed)).toBe(true);
  });

  it("parses error into a typed value", () => {
    const parsed = JSON.parse(
      '{"kind":"error","code":"protocol.parse","message":"invalid JSON"}',
    );

    expect(isServerMessage(parsed)).toBe(true);
    const message = parsed as ServerMessage;
    expect(message).toEqual({
      kind: "error",
      code: "protocol.parse",
      message: "invalid JSON",
    });
  });

  it("parses view.definition into a typed value", () => {
    const view = sampleView();
    const parsed = {
      kind: "view.definition",
      project_id: "demo",
      view_id: "home",
      version: 7,
      view,
    };

    expect(isServerMessage(parsed)).toBe(true);
    expect(isView(view)).toBe(true);
  });

  it("parses history.result into a typed value", () => {
    const parsed = {
      kind: "history.result",
      request_id: "r1",
      tag_path: "rockwell-1/Pressure",
      points: [{ ts_ms: 10, value: { type: "real", value: 2.5 }, quality: "good" }],
    };

    expect(isServerMessage(parsed)).toBe(true);
  });

  it("parses auth.result and user.list into typed values", () => {
    expect(
      isServerMessage({
        kind: "auth.result",
        session_token: "jwt",
        user_id: "u1",
        roles: ["Administrator"],
        error: null,
      }),
    ).toBe(true);
    expect(
      isServerMessage({
        kind: "user.list",
        users: [{ id: "u1", username: "admin", roles: ["Administrator"] }],
      }),
    ).toBe(true);
  });

  it("validates occurrence fields while retaining legacy alarm frames", () => {
    const ack = { kind: "alarm.ack", alarm_id: "pressure", occurrence_id: "trip-1" };
    const event = {
      ...ack, kind: "alarm.event", label: "Pressure", state: "active", priority: 2,
      tag_path: "tank/pressure", value: { type: "real", value: 0 }, quality: "good",
      activated_at_ms: 10, cleared_at_ms: 20, acknowledged_at_ms: null,
      transitioned_at_ms: 20, message: "High pressure",
    };
    expect(isClientMessage(ack)).toBe(true);
    expect(isServerMessage(event)).toBe(true);
    for (const occurrence_id of ["", "  ", null, 54]) {
      expect(isClientMessage({ ...ack, occurrence_id })).toBe(false);
      expect(isServerMessage({ ...event, occurrence_id })).toBe(false);
    }
    for (const field of ["cleared_at_ms", "acknowledged_at_ms"]) {
      expect(isServerMessage({ ...event, [field]: "0" })).toBe(false);
      expect(isServerMessage({ ...event, [field]: Infinity })).toBe(false);
      expect(isServerMessage({ ...event, [field]: 0 })).toBe(true);
    }
  });

  it("parses alarm.event into a typed value", () => {
    expect(
      isServerMessage({
        kind: "alarm.event",
        alarm_id: "pressure-high",
        label: "High pressure",
        priority: 2,
        state: "active",
        tag_path: "rockwell-1/Pressure",
        value: { type: "real", value: 250 },
        quality: "good",
        activated_at_ms: 10,
        transitioned_at_ms: 10,
        message: "Pressure high: 250",
      }),
    ).toBe(true);
  });

  it("parses audit events and query results into typed values", () => {
    const entry = {
      id: 1,
      ts_ms: 10,
      user: "admin",
      session_id: null,
      source_ip: "127.0.0.1:8080",
      kind: "AuthLogin",
      payload: { type: "AuthLogin", username: "admin", success: true, reason: null },
    };

    expect(isServerMessage({ kind: "audit.event", entry })).toBe(true);
    expect(
      isServerMessage({
        kind: "audit.query_result",
        request_id: "audit-r1",
        entries: [entry],
        total: 1,
      }),
    ).toBe(true);
  });

  it("parses project backup server messages into typed values", () => {
    expect(
      isServerMessage({
        kind: "project.export_ready",
        request_id: "backup-r1",
        download_url: "/api/projects/demo/backup/token",
        size_bytes: 42,
      }),
    ).toBe(true);
    expect(
      isServerMessage({
        kind: "project.import_progress",
        request_id: "restore-r1",
        phase: "importing",
        percent: 50,
      }),
    ).toBe(true);
    expect(
      isServerMessage({
        kind: "project.import_result",
        request_id: "restore-r1",
        ok: true,
        error: null,
      }),
    ).toBe(true);
  });

  it("rejects malformed view definitions defensively", () => {
    expect(isView({ ...sampleView(), id: undefined })).toBe(false);
    expect(
      isView({
        ...sampleView(),
        root: { ...sampleView().root, kind: undefined },
      }),
    ).toBe(false);
  });

  it("rejects unknown message kinds defensively", () => {
    expect(isClientMessage({ kind: "project.delete" })).toBe(false);
    expect(isServerMessage({ kind: "project.deleted" })).toBe(false);
  });

  it("rejects malformed values defensively", () => {
    for (const value of [
      null,
      undefined,
      {},
      [],
      "tag.update",
      42,
      { kind: "unknown" },
      { kind: "tag.update" },
    ]) {
      expect(isClientMessage(value)).toBe(false);
      expect(isServerMessage(value)).toBe(false);
    }

    expect(isTagValue({ type: "real", value: "2.5" })).toBe(false);
    expect(isTagValue({ type: "bool", value: 1 })).toBe(false);
    expect(isQuality("excellent")).toBe(false);
  });
});

function sampleView(): View {
  return {
    id: "home",
    title: "Home",
    schema_version: 1,
    root: {
      id: "root",
      kind: "Container",
      props: {},
      bindings: [],
      children: [
        {
          id: "nested",
          kind: "Container",
          props: {},
          bindings: [],
          children: [
            {
              id: "pressure",
              kind: "ValueDisplay",
              props: { format: "number" },
              bindings: [
                {
                  prop: "value",
                  source: { kind: "tag", path: "rockwell-1/Pressure" },
                },
              ],
              children: [],
            },
          ],
        },
      ],
    },
  };
}

it("distinguishes setpoint requests, lookups, watches and observed decisions", () => {
  const target = { project_id: "cell", view_id: "main" };
  const item = { request_id: "once", action: "pump.speed" };
  const request = { kind: "command.setpoint", ...item, unit: "rpm", value: 15.5, confirmed: true };
  const watch = { kind: "command.watch", ...target };
  const lookup = { kind: "command.lookup", ...item };
  for (const frame of [request, watch, lookup]) {
    expect(isClientMessage(frame)).toBe(true);
    expect(isClientMessage({ ...frame, path: "other" })).toBe(false);
  }
  for (const invalid of [{ value: "15" }, { value: Infinity }, { confirmed: 1 }, { unit: false }])
    expect(isClientMessage({ ...request, ...invalid })).toBe(false);
  const ready = { kind: "command.ready", ...target, request_id: "once", actions: [item.action] };
  const limits = { unit: "rpm", min: 0, max: 80, scale: 2, offset: -1 };
  const offer = (policy: object) => ({ ...ready, setpoints: { [item.action]: policy } });
  expect(isServerMessage(offer(limits))).toBe(true);
  for (const invalid of [{ scale: 0 }, { min: 100 }, { offset: NaN }, { unit: "" }])
    expect(isServerMessage(offer({ ...limits, ...invalid }))).toBe(false);
  const status = { kind: "command.status", ...item, outcome: "accepted", reason: "sent" };
  expect(isServerMessage(status)).toBe(true);
  expect(isServerMessage({ ...status, requested: 0, accepted: 0, unit: "rpm" })).toBe(true);
  expect(isServerMessage({ ...status, accepted: "0" })).toBe(false);
  expect(isServerMessage({ ...status, requested: Infinity })).toBe(false);
  expect(isServerMessage({ ...status, outcome: "running" })).toBe(false);
});

it("keeps Boolean command targets and values off the wire", () => {
  const request = {
    kind: "command.request",
    request_id: "once",
    action: "machine.start",
  };
  expect(isClientMessage(request)).toBe(true);
  expect(isClientMessage({ ...request, value: true })).toBe(false);
  expect(isClientMessage({ ...request, path: "cell/start" })).toBe(false);
  expect(
    isServerMessage({
      kind: "command.ready",
      project_id: "cell",
      view_id: "main",
      request_id: "once",
      actions: ["machine.start"],
    }),
  ).toBe(true);
  const result = {
    kind: "command.result",
    request_id: "once",
    outcome: "accepted",
    reason: "accepted",
  };
  expect(isServerMessage(result)).toBe(true);
  expect(isServerMessage({ ...result, outcome: "running" })).toBe(false);
});

it("accepts bounded diagnostic observations without raw values", () => {
  const request = {kind:"project.diagnostics",project_id:"demo",request_id:"review",version:5,generation:1};
  expect(isClientMessage(request)).toBe(true);
  expect(isClientMessage({...request,version:-1})).toBe(false);
  const report = {version:5,generation:1,observed_at_ms:100,drivers:[false],signals:[{quality:null,changes:0}],script_failures:null};
  const result = {kind:"project.diagnostics_result",project_id:"demo",request_id:"review",report,error:null};
  expect(isServerMessage(result)).toBe(true);
  expect(isServerMessage({...result,report:{...report,signals:[{quality:"good",changes:1,value:33}]}})).toBe(false);
  expect(isServerMessage({...result,report:{...report,drivers:Array(257).fill(true)}})).toBe(false);
  expect(isServerMessage({...result,report:null,error:"permission_denied"})).toBe(true);
});

it("checks revision requests and correlated results",()=>{
 const request={kind:"project.revision",project_id:"demo",request_id:"review",action:"publish",version:5,generation:1,views:null};
 expect(isClientMessage(request)).toBe(true);
 expect(isClientMessage({...request,action:"stage"})).toBe(false);
 expect(isClientMessage({...request,generation:-1})).toBe(false);
 const result={kind:"project.revision_result",project_id:"demo",request_id:"review",state:{version:6,generation:2,draft:null,previous:null,managed:true},error:null};
 expect(isServerMessage(result)).toBe(true);
 expect(isServerMessage({...result,state:{...result.state,draft:[{}]}})).toBe(false);
});

it("checks complete deployment requests and results", () => {
  const application = {
    project_id: "demo",
    schema_version: 1,
    views: [sampleView()],
    tags: [{ path: "line/p", driver: "line", address: "p" }],
    alarms: [],
  };
  const request = {
    kind: "project.deploy",
    project_id: "demo",
    request_id: "stage",
    action: "stage",
    version: 0,
    generation: 0,
    application,
  };
  expect(isClientMessage(request)).toBe(true);
  const monitor = { ...application, modbus_poll_ms: 200 };
  expect(isClientMessage({ ...request, application: monitor })).toBe(true);
  for (const modbus_poll_ms of [0, 49, 60001, 50.5, "100", null]) {
    expect(isClientMessage({ ...request, application: { ...application, modbus_poll_ms } })).toBe(false);
  }
  expect(isClientMessage({ ...request, action: "review" })).toBe(true);
  expect(
    isClientMessage({
      ...request,
      application: { ...application, alarms: undefined },
    }),
  ).toBe(false);
  expect(
    isClientMessage({
      ...request,
      application: { ...application, project_id: "other" },
    }),
  ).toBe(false);
  expect(isClientMessage({ ...request, action: "publish" })).toBe(false);
  const result = {
    kind: "project.deploy_result",
    project_id: "demo",
    request_id: "stage",
    state: {
      version: 0,
      generation: 1,
      draft: application,
      previous: null,
      managed: false,
    },
    error: null,
  };
  expect(isServerMessage(result)).toBe(true);
  expect(
    isServerMessage({
      ...result,
      state: { ...result.state, draft: { ...application, tags: [{}] } },
    }),
  ).toBe(false);
});

it("validates report operations without client-supplied identity or file paths", () => {
  const request = {
    kind: "report.request",
    project_id: "demo",
    request_id: "one",
    command: { action: "start" },
  };
  expect(isClientMessage(request)).toBe(true);
  const named = { ...request, command: { action: "job_list" }, job_id: "quality" };
  expect(isClientMessage(named)).toBe(true);
  expect(isClientMessage({ ...named, job_id: "../invalid" })).toBe(false);
  expect(isClientMessage({ ...request, job_id: "quality" })).toBe(false);
  const history = { action: "job_history", query: "failed" };
  expect(isClientMessage({ ...request, command: history })).toBe(true);
  expect(isClientMessage({ ...request, command: { ...history, owner: "admin" } })).toBe(false);
  expect(isClientMessage({ ...request, command: { ...history, query: "é".repeat(65) } })).toBe(false);
  const job = { action: "job_start", revision: "one" };
  expect(isClientMessage({ ...request, command: job })).toBe(true);
  const start = (parameters: unknown) => isClientMessage({ ...request, command: { ...job, parameters } });
  expect(start({ minutes: 2.5, unit: "L", include_quality: false })).toBe(true);
  for (const invalid of [null, [], { minutes: Infinity }, { options: [] }, { "bad key": true }])
    expect(start(invalid)).toBe(false);
  expect(isClientMessage({ ...request, command: { ...job, owner: "admin" } })).toBe(false);
  expect(isClientMessage({ ...request, owner: "admin" })).toBe(false);
  expect(
    isClientMessage({
      ...request,
      command: { action: "download", id: "one", format: "html" },
    }),
  ).toBe(false);
  const result = {
    kind: "report.result",
    project_id: "demo",
    request_id: "one",
    error: null,
    report: {
      name: "flow",
      revision: "r",
      jobs: [{ id: "one", scheduled: false, queued_at: 1, log: "", state: "running", error: null }],
      data: null,
    },
  };
  expect(isServerMessage(result)).toBe(true);
  const limits = { max_workers: 2, queue_depth: 1, memory_mib: 128, cpu_seconds: 3 };
  const resources = { limits, active: 1, queued: 2, rejected: 0 };
  const capacity = (fields: object) => isServerMessage({ ...result,
    report: { ...result.report, resources: { ...resources, ...fields } } });
  expect(capacity({})).toBe(true);
  for (const invalid of [{ active: 3 }, { queued: 18 }, { rejected: -1 }, { limits: { ...limits, cpu_seconds: 0 } }])
    expect(capacity(invalid)).toBe(false);
  const identified = { ...result.report, job_id: "quality", catalog: [{ id: "quality", name: "Quality" }] };
  expect(isServerMessage({ ...result, report: identified })).toBe(true);
  expect(isServerMessage({ ...result, report: { ...identified, job_id: "missing" } })).toBe(false);
  expect(isServerMessage({ ...result, report: { ...identified, catalog: [...identified.catalog, ...identified.catalog] } })).toBe(false);
  const fields = (parameters: unknown) => isServerMessage({ ...result, report: {
    ...identified, catalog: [{ ...identified.catalog[0], parameters }],
  } });
  expect(fields({ minutes: { type: "number", min: 1, max: 60 } })).toBe(true);
  expect(fields({ minutes: { type: "number", min: 60, max: 1 } })).toBe(false);
  expect(fields({ unit: { type: "choice", options: ["L", "L"] } })).toBe(false);
  const past = { ...result.report.jobs[0], state: "complete", origin: { name: "Flow", revision: "r", finished_at: 2 } };
  expect(isServerMessage({ ...result, report: { ...result.report, jobs: [past] } })).toBe(true);
  expect(isServerMessage({ ...result, report: { ...result.report, jobs: [{ ...past, origin: {} }] } })).toBe(false);
  const running = { ...result.report.jobs[0], progress: 45 };
  expect(isServerMessage({ ...result, report: { ...result.report, jobs: [running] } })).toBe(true);
  expect(isServerMessage({ ...result, report: { ...result.report, jobs: [{ ...running, progress: 110 }] } })).toBe(false);
  expect(
    isServerMessage({ ...result, report: { ...result.report, jobs: [{}] } }),
  ).toBe(false);
});
