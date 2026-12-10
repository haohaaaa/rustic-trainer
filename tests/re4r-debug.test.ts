import assert from "node:assert/strict";
import { test } from "node:test";
import { run } from "../scripts/re4r-debug.ts";

test("agent runtime commands preserve log cursors and typed RPC parameters", async () => {
  const calls: unknown[] = [];
  const call = async (method: string, params?: Record<string, unknown>) => {
    calls.push([method, params]);
    return null;
  };
  await run(["snapshot"], false, {}, call);
  await run(["logs", "512"], false, { since: "23" }, call);
  await run(["perf"], false, { reset: true }, call);
  await run(["crash"], false, {}, call);
  await run(
    ["rpc", "mem.read", '{"address":"0x1234","offsets":[1,-2,3]}'],
    false,
    {},
    call,
  );
  await assert.rejects(
    run(["rpc", "mem.read", "[]"], false, {}, call),
    /JSON object/,
  );
  await assert.rejects(
    run(["logs"], false, { since: "-1" }, call),
    /nonnegative integer/,
  );
  assert.deepEqual(calls, [
    ["game.snapshot", undefined],
    ["logs.tail", { limit: 512, since_seq: 23 }],
    ["perf.stats", { reset: true }],
    ["crash.latest", undefined],
    ["mem.read", { address: "0x1234", offsets: [1, -2, 3] }],
  ]);
});

test("reload verifies the fresh generation in the same process after the pipe is replaced", async () => {
  const before = { pid: 42, reload: { generation: 1, state: "active" } };
  const after = {
    pid: 42,
    reload: { generation: 2, state: "active", previous_unloaded: true },
  };
  const calls: string[] = [];
  const call = async (method: string) => {
    calls.push(method);
    if (method === "trainer.reload")
      throw new Error("Trainer pipe closed before replying");
    return calls.length === 1 ? before : after;
  };
  assert.deepEqual(await run(["reload"], false, {}, call), {
    command: "reload",
    payload: after,
  });
  assert.deepEqual(calls, ["status", "trainer.reload", "status"]);
});

test("reload rejects an unverified unload or a game restart", async () => {
  for (const [pid, expected] of [
    [42, /unloading/],
    [43, /PID changed/],
  ] as const) {
    let checks = 0;
    const call = async (method: string) => {
      if (method !== "status") return { requested: true };
      if (checks++ === 0) return { pid: 42, reload: { generation: 1 } };
      return {
        pid,
        reload: { generation: 2, state: "active", previous_unloaded: false },
      };
    };
    await assert.rejects(run(["reload"], false, {}, call), expected);
  }
});

test("reload stages the selected full ZIP before requesting the update", async () => {
  const calls: string[] = [];
  const before = {
    pid: 42,
    reload: { generation: 1, state: "active", staging_path: "target.dll" },
  };
  const after = {
    pid: 42,
    reload: { generation: 2, state: "active", previous_unloaded: true },
  };
  const call = async (method: string) => {
    calls.push(method);
    if (method === "trainer.reload") return { requested: true };
    return calls.length === 1 ? before : after;
  };
  const stage = async (archive: string, target: string) => {
    calls.push(`${archive} → ${target}`);
  };
  const result = await run(
    ["reload"],
    false,
    { package: "Trainer.zip" },
    call,
    stage,
  );
  assert.deepEqual(calls, [
    "status",
    "Trainer.zip → target.dll",
    "trainer.reload",
    "status",
  ]);
  assert.deepEqual(result, { command: "reload", payload: after });
});

test("UI commands keep node IDs as strings and preserve the value type", async () => {
  const id = "18446744073709551614";
  const snapshot = "test-snapshot";
  const reply = { state: "applied" };
  const calls: unknown[] = [];
  const call = async (method: string, params?: Record<string, unknown>) => {
    calls.push([method, params]);
    return reply;
  };
  await run(["ui", "show"], false, {}, call);
  await run(["ui", "tree"], false, { json: true }, call);
  await run(["ui", "click", snapshot, id], false, {}, call);
  await run(["ui", "set", snapshot, id], false, { text: "" }, call);
  const result = await run(
    ["ui", "set", snapshot, id],
    false,
    { number: "-2.5" },
    call,
  );
  await run(["ui", "hide"], false, {}, call);
  assert.deepEqual(calls, [
    ["ui.show", undefined],
    ["ui.tree", undefined],
    ["ui.click", { snapshot, id }],
    ["ui.set", { snapshot, id, value: "" }],
    ["ui.set", { snapshot, id, value: -2.5 }],
    ["ui.hide", undefined],
  ]);
  assert.deepEqual(result, { command: "ui", payload: reply });
});

test("UI commands reject bad input and propagate an unknown result without retrying", async () => {
  let calls = 0;
  const call = async () => {
    calls += 1;
    throw new Error("UI operation result unknown");
  };
  const args = ["ui", "set", "snapshot", "1"];
  for (const options of [
    {},
    { number: "NaN" },
    { number: " " },
    { text: "text", number: "2" },
    { text: "字".repeat(1366) },
  ]) {
    await assert.rejects(run(args, false, options, call), /--text|--number/);
  }
  await assert.rejects(
    run(["ui", "click", "snapshot", "garbage"], false, {}, call),
    /Expected ui/,
  );
  await assert.rejects(
    run(["ui", "hide", "extra"], false, {}, call),
    /Expected ui/,
  );
  await assert.rejects(
    run(["ui", "tree"], false, { text: "x" }, call),
    /not supported/,
  );
  assert.equal(calls, 0);
  await assert.rejects(run(args, false, { text: "x" }, call), /result unknown/);
  assert.equal(calls, 1);
});

test("logs, screenshots and Lua eval keep their existing RPC contract", async () => {
  const calls: unknown[] = [];
  const call = async (method: string, params?: Record<string, unknown>) => {
    calls.push([method, params]);
    if (method === "lua.eval") return { job_id: "job-1" };
    if (method === "lua.result") return { state: "succeeded", job_id: "job-1" };
    return {};
  };
  await run(["logs", "12"], false, {}, call);
  await run(["screenshot"], false, { ui: true, out: "test.png" }, call);
  await run(["eval", "return 42"], false, { name: "Check" }, call);
  assert.deepEqual(calls, [
    ["logs.tail", { limit: 12 }],
    ["screenshot.capture", { include_ui: true, path: "test.png" }],
    ["lua.eval", { source: "return 42", name: "Check" }],
    ["lua.result", { job_id: "job-1" }],
  ]);
});

test("result --file reads a persisted Lua job record offline", async () => {
  const { mkdtemp, rm, writeFile } = await import("node:fs/promises");
  const { tmpdir } = await import("node:os");
  const { join } = await import("node:path");
  const dir = await mkdtemp(join(tmpdir(), "re4r-debug-job-"));
  const jobFile = join(dir, "sess-1.json");
  try {
    const sample = {
      job_id: "sess-1",
      state: "succeeded",
      source: "a".repeat(64 * 1024),
      detail: {
        value: 123,
        stdout: "b".repeat(470 * 1024),
        elapsed_ms: 1.5,
        error: null,
      },
    };
    await writeFile(jobFile, JSON.stringify(sample), "utf8");
    const out = await run(["result"], false, { file: jobFile }, async () => {
      throw new Error("RPC must not be called for offline result --file");
    });
    assert.equal(out.command, "result");
    assert.deepEqual(out.payload, sample);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
