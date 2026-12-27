import fs, { open } from "node:fs/promises";
import { createConnection } from "node:net";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { stageCoreFromPackage } from "./re4r-core-stage.ts";

async function isMainModule(
  moduleUrl: string,
  scriptPath = process.argv[1],
): Promise<boolean> {
  if (!scriptPath) return false;
  const modulePath = path.resolve(fileURLToPath(moduleUrl));
  const executedPath = path.resolve(scriptPath);
  if (modulePath === executedPath) return true;
  try {
    const [moduleRealPath, executedRealPath] = await Promise.all([
      fs.realpath(modulePath),
      fs.realpath(executedPath),
    ]);
    return moduleRealPath === executedRealPath;
  } catch {
    return false;
  }
}

const pipe = "\\\\.\\pipe\\rustic-trainer-debug";
const maximumFrame = 512 * 1024;
const maximumJobRecord = 1024 * 1024;
const terminalStates = new Set([
  "succeeded",
  "failed",
  "canceled",
  "interrupted",
]);

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

class RpcError extends Error {
  constructor(
    readonly detail: unknown,
    readonly returnCode = 1,
  ) {
    super("Trainer RPC failed");
  }
}

function exchange(request: string, uiAction: boolean): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const client = createConnection(pipe);
    let size = 0;
    let sent = false;
    const chunks: Buffer[] = [];
    const fail = (error: unknown) => {
      client.destroy();
      reject(
        sent && uiAction
          ? new RpcError({
              code: -32025,
              message: "UI operation result unknown; inspect the current UI",
              cause: String(error),
            })
          : error,
      );
    };
    client.setTimeout(3200, () => fail(new Error("Trainer RPC timed out")));
    client.once("error", fail);
    client.once("close", () =>
      fail(new Error("Trainer pipe closed before replying")),
    );
    client.once("connect", () => {
      sent = true;
      client.write(request);
    });
    client.on("data", (chunk: Buffer) => {
      const end = chunk.indexOf(10);
      const part = end < 0 ? chunk : chunk.subarray(0, end);
      size += part.length;
      if (size > maximumFrame) {
        fail(new Error("Trainer RPC response is too large"));
        return;
      }
      chunks.push(part);
      if (end < 0) return;
      client.pause();
      client.end();
      try {
        const response: unknown = JSON.parse(
          Buffer.concat(chunks, size).toString("utf8"),
        );
        resolve(response);
      } catch (error) {
        fail(error);
      }
    });
  });
}

async function rpc(
  method: string,
  params?: Record<string, unknown>,
): Promise<unknown> {
  const request = `${JSON.stringify({ jsonrpc: "2.0", id: 1, method, params })}\n`;
  if (Buffer.byteLength(request) > maximumFrame) {
    throw new Error("Trainer RPC request is too large");
  }
  let response: unknown;
  const uiAction =
    method === "ui.click" ||
    method === "ui.set" ||
    method === "ui.show" ||
    method === "ui.hide";
  for (let attempt = 0; ; attempt += 1) {
    try {
      response = await exchange(request, uiAction);
      break;
    } catch (error) {
      if (!isObject(error) || error.code !== "EBUSY" || attempt === 12)
        throw error;
      await delay(50);
    }
  }
  if (!isObject(response) || response.jsonrpc !== "2.0" || response.id !== 1) {
    throw new Error("Invalid Trainer RPC response");
  }
  if ("error" in response) throw new RpcError(response.error);
  if (!("result" in response))
    throw new Error("Trainer RPC response is missing its result");
  return response.result;
}

async function readBoundedFile(
  path: string,
  maximum: number,
  label: string,
): Promise<Buffer> {
  const file = await open(path, "r");
  try {
    const stat = await file.stat();
    if (!stat.isFile() || stat.size > maximum) {
      throw new Error(
        `${label} must be a regular file of at most ${maximum} bytes`,
      );
    }
    const bytes = Buffer.alloc(maximum + 1);
    let size = 0;
    while (size < bytes.length) {
      const { bytesRead } = await file.read(bytes, size, bytes.length - size);
      if (bytesRead === 0) break;
      size += bytesRead;
    }
    if (size > maximum) throw new Error(`${label} exceeds ${maximum} bytes`);
    return bytes.subarray(0, size);
  } finally {
    await file.close();
  }
}

async function scriptSource(path: string): Promise<string> {
  const bytes = await readBoundedFile(path, 64 * 1024, "Lua source");
  return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
}

async function readTrace(path: string, expectedJobId?: string) {
  const bytes = await readBoundedFile(path, 128 * 1024, "Lua trace");
  // The writer may have been killed partway through the last line.
  const text = new TextDecoder("utf-8", { fatal: true }).decode(
    bytes.subarray(0, bytes.lastIndexOf(10) + 1),
  );
  const records: Record<string, unknown>[] = [];
  let jobId = expectedJobId;
  let complete = false;
  let lastCheckpoint: Record<string, unknown> | null = null;
  for (const [index, line] of text.trimEnd().split("\n").entries()) {
    if (!line && text.length === 0) break;
    const record: unknown = JSON.parse(line);
    if (
      !isObject(record) ||
      typeof record.job_id !== "string" ||
      record.sequence !== index + 1 ||
      typeof record.timestamp !== "number" ||
      (jobId !== undefined && record.job_id !== jobId) ||
      complete ||
      index >= 66 ||
      (index === 0
        ? record.event !== "start"
        : !(
            (record.event === "checkpoint" &&
              typeof record.label === "string" &&
              index <= 64) ||
            (record.event === "finish" && typeof record.ok === "boolean")
          ))
    ) {
      throw new Error(`Invalid Lua trace record at line ${index + 1}`);
    }
    jobId ??= record.job_id;
    complete = record.event === "finish";
    if (record.event === "checkpoint") lastCheckpoint = record;
    records.push(record);
  }
  return {
    job_id: jobId ?? null,
    trace_path: path,
    complete,
    last_checkpoint: lastCheckpoint,
    records,
  };
}

async function readStdinSource(label = "Lua source"): Promise<string> {
  const maximum = 64 * 1024;
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(String(chunk));
    size += buf.length;
    if (size > maximum) throw new Error(`${label} exceeds ${maximum} bytes`);
    chunks.push(buf);
  }
  return new TextDecoder("utf-8", { fatal: true }).decode(
    Buffer.concat(chunks, size),
  );
}

async function submitAndWait(
  method: "lua.eval" | "lua.rerun" | "lua.saved.run",
  params: Record<string, unknown>,
  trace: boolean,
  call: typeof rpc,
): Promise<unknown> {
  if (trace) {
    const status = await call("status");
    if (!isObject(status) || status.checkpoint_trace !== true) {
      throw new Error(
        "Trainer and Lua bridge must support checkpoint tracing and be ready",
      );
    }
  }
  const accepted = await call(method, trace ? { ...params, trace } : params);
  if (!isObject(accepted) || typeof accepted.job_id !== "string") {
    throw new Error("Trainer did not return a Lua job ID");
  }
  const jobId = accepted.job_id;
  const tracePath =
    typeof accepted.trace_path === "string" ? accepted.trace_path : undefined;
  if (trace && !tracePath) {
    throw new RpcError(
      { message: "Trainer did not return the trace path", job_id: jobId },
      2,
    );
  }
  const deadline = performance.now() + 5000;
  let state = "queued";
  while (performance.now() < deadline) {
    await delay(80);
    try {
      const result = await call("lua.result", { job_id: jobId });
      if (!isObject(result) || typeof result.state !== "string") {
        throw new Error("Invalid Lua job response");
      }
      state = result.state;
      if (terminalStates.has(state)) {
        if (state !== "succeeded") process.exitCode = 1;
        return result;
      }
    } catch (error) {
      const detail: Record<string, unknown> = {
        message: "Lua job submitted; result could not be read",
        job_id: jobId,
        cause: error instanceof RpcError ? error.detail : String(error),
      };
      if (tracePath) {
        detail.trace_path = tracePath;
        try {
          const saved = await readTrace(tracePath, jobId);
          detail.last_checkpoint = saved.last_checkpoint;
          detail.trace_complete = saved.complete;
        } catch (traceError) {
          detail.trace_error = String(traceError);
        }
      }
      throw new RpcError(detail, 2);
    }
  }
  process.exitCode = 2;
  return { job_id: jobId, state, wait_timed_out: true, trace_path: tracePath };
}

function parseOptionalLimit(
  arg: string | undefined,
  max: number,
): number | undefined {
  if (arg === undefined) return undefined;
  const n = Number(arg);
  if (!Number.isInteger(n) || n < 1 || n > max) {
    throw new Error(`limit must be an integer in 1..=${max}`);
  }
  return n;
}

const USAGE = [
  "Usage: pnpm debug [--json|--pretty] [--trace] <command>",
  "  status                 Show Trainer & Lua bridge status",
  "  reload [--package <zip>]  Reload, optionally updating from the same Fluffy ZIP",
  "  logs [limit] [--since <seq>] [--grep <pattern>] [--reframework]  Read recent logs or re2_framework_log.txt tail",
  "  snapshot               Read the latest sampled game state",
  "  perf [--reset]         Read or reset Trainer callback timings",
  "  crash [--file <path>]  Read the latest crash report, optionally offline",
  "  rpc <method> [<params-json> | -]  Call the local Debug RPC (use '-' for stdin)",
  "  history [limit]        List recent Lua requests (1..=32)",
  "  eval <source | ->      Execute inline Lua (or '-' to read stdin)",
  "  lua --file <path>      Execute a Lua file",
  "  eval/lua --name <name> --description <text>  Attach optional metadata",
  "  saved list|get|save|update|delete|run  Manage saved scripts",
  "    save --name <name> [--description <text>] (--file <path> | --job <id>)",
  "    update <id> [--name <name>] [--description <text>] [--file <path>]",
  "    get|delete|run <id>",
  "  rerun [job-id | #seq]  Re-run latest job (or specific #seq / job-id)",
  "  result (<job-id> | --file <path>)  Fetch result of a Lua job, optionally offline",
  "  trace --file <path>    Read a saved checkpoint trace without the game",
  "  screenshot [--out <p>] [--ui]  Capture current game frame to PNG",
  "  ui show | ui hide    Show or hide the Trainer window",
  "  ui tree              Inspect the visible Trainer UI",
  "  ui click <snapshot> <id>  Click a Trainer control",
  "  ui set <snapshot> <id> (--text <value> | --number <value>)",
  "  --trace                Persist checkpoint(label) calls from eval, lua or rerun",
].join("\n");

export async function run(
  args: string[],
  trace: boolean,
  options: Record<string, unknown>,
  call = rpc,
  stage = stageCoreFromPackage,
): Promise<{ command: string; payload: unknown }> {
  if (args.length === 0 || args[0] === "-h" || args[0] === "--help") {
    throw new Error(USAGE);
  }
  const [cmd, ...rest] = args;
  const allowedByCommand: Record<string, string[]> = {
    eval: ["name", "description"],
    lua: ["file", "name", "description"],
    trace: ["file"],
    screenshot: ["out", "ui"],
    reload: ["package"],
    logs: ["since", "grep", "reframework"],
    perf: ["reset"],
    crash: ["file"],
    result: ["file"],
    ui: rest[0] === "set" ? ["text", "number"] : [],
    saved:
      rest[0] === "save"
        ? ["name", "description", "file", "job"]
        : rest[0] === "update"
          ? ["name", "description", "file"]
          : [],
  };
  const allowed = new Set([
    "json",
    "pretty",
    "trace",
    "help",
    ...(allowedByCommand[cmd ?? ""] ?? []),
  ]);
  for (const key of Object.keys(options)) {
    if (!allowed.has(key))
      throw new Error(`Option --${key} is not supported by ${cmd}`);
  }
  if (
    trace &&
    cmd !== "eval" &&
    cmd !== "lua" &&
    cmd !== "rerun" &&
    !(cmd === "saved" && rest[0] === "run")
  ) {
    throw new Error("--trace is supported by eval, lua, rerun and saved run");
  }
  if (cmd === "reload" && rest.length === 0) {
    const before = await call("status");
    if (
      !isObject(before) ||
      typeof before.pid !== "number" ||
      !isObject(before.reload) ||
      typeof before.reload.generation !== "number"
    ) {
      throw new Error("This Trainer was not started with the resident loader.");
    }
    const oldGeneration = before.reload.generation;
    if (typeof options.package === "string") {
      if (
        before.reload.state === "requested" ||
        before.reload.state === "preparing"
      ) {
        throw new Error("Trainer reload is already in progress.");
      }
      if (typeof before.reload.staging_path !== "string") {
        throw new Error(
          "This Trainer loader does not support updating from a package.",
        );
      }
      await stage(options.package, before.reload.staging_path);
    }
    try {
      await call("trainer.reload");
    } catch (error) {
      // The old pipe may disconnect before acknowledging. Verify by reading
      // the new status without submitting a second reload request.
      if (error instanceof RpcError) throw error;
    }
    const deadline = Date.now() + 15_000;
    do {
      const after = await call("status").catch(() => undefined);
      if (isObject(after) && isObject(after.reload)) {
        if (after.pid !== before.pid) {
          throw new Error("The game PID changed during the reload.");
        }
        if (
          after.reload.state === "active" &&
          typeof after.reload.generation === "number" &&
          after.reload.generation > oldGeneration
        ) {
          if (after.reload.previous_unloaded !== true) {
            throw new Error(
              "The new core started, but unloading the previous DLL was not verified.",
            );
          }
          return { command: "reload", payload: after };
        }
        if (
          [
            "candidate_rejected",
            "cleanup_timed_out",
            "rolled_back",
            "start_failed",
          ].includes(String(after.reload.state))
        ) {
          throw new Error(
            `Trainer reload stopped: ${String(after.reload.state)}. See re2_framework_log.txt.`,
          );
        }
      }
      await delay(200);
    } while (Date.now() < deadline);
    throw new Error(
      "Reload outcome unknown. Check the Trainer UI or re2_framework_log.txt before retrying.",
    );
  }
  if (cmd === "ui") {
    const [action, snapshot, id, ...extra] = rest;
    if (
      (action === "show" || action === "hide" || action === "tree") &&
      rest.length === 1
    ) {
      return { command: "ui", payload: await call(`ui.${action}`) };
    }
    if (
      !snapshot ||
      !id ||
      !/^[0-9]+$/.test(id) ||
      extra.length !== 0 ||
      (action !== "click" && action !== "set")
    ) {
      throw new Error(
        "Expected ui show, ui hide, ui tree, ui click <snapshot> <id> or ui set <snapshot> <id>",
      );
    }
    if (action === "click") {
      return {
        command: "ui",
        payload: await call("ui.click", { snapshot, id }),
      };
    }
    const { text, number } = options;
    if (typeof text === "string" && number === undefined) {
      if (Buffer.byteLength(text) > 4096)
        throw new Error("--text must be at most 4096 UTF-8 bytes");
      return {
        command: "ui",
        payload: await call("ui.set", { snapshot, id, value: text }),
      };
    }
    if (typeof number === "string" && text === undefined && number.trim()) {
      const value = Number(number);
      if (Number.isFinite(value)) {
        return {
          command: "ui",
          payload: await call("ui.set", { snapshot, id, value }),
        };
      }
    }
    throw new Error(
      "ui set requires exactly one of --text or a finite --number",
    );
  }
  if (cmd === "saved") {
    const [action, ...input] = rest;
    if (action === "list" && input.length === 0)
      return { command: "saved", payload: await call("lua.saved.list") };
    if (
      (action === "get" || action === "delete" || action === "run") &&
      input.length === 1 &&
      input[0]
    ) {
      const params = { id: input[0] };
      return {
        command: "saved",
        payload:
          action === "run"
            ? await submitAndWait("lua.saved.run", params, trace, call)
            : await call(`lua.saved.${action}`, params),
      };
    }
    if (action === "save" || action === "update") {
      const params: Record<string, unknown> = {};
      if (action === "update") {
        if (!input[0] || input[0].startsWith("--"))
          throw new Error("saved update requires an ID");
        params.id = input[0];
      }
      if (action === "save" && input.length !== 0) throw new Error(USAGE);
      if (action === "update" && input.length !== 1) throw new Error(USAGE);
      if (typeof options.name === "string") params.name = options.name;
      if (typeof options.description === "string")
        params.description = options.description;
      if (typeof options.file === "string")
        params.source = await scriptSource(options.file);
      if (typeof options.job === "string" && action === "save")
        params.job_id = options.job;
      if (options.job !== undefined && action !== "save")
        throw new Error("--job is only supported by saved save");
      if (
        action === "save" &&
        (params.source === undefined) === (params.job_id === undefined)
      )
        throw new Error("saved save requires exactly one of --file or --job");
      return {
        command: "saved",
        payload: await call(`lua.saved.${action}`, params),
      };
    }
    throw new Error(USAGE);
  }
  if (
    cmd === "trace" &&
    rest.length === 0 &&
    typeof options.file === "string"
  ) {
    return { command: "trace", payload: await readTrace(options.file) };
  }
  if (cmd === "status" && rest.length === 0) {
    return { command: "status", payload: await call("status") };
  }
  if (cmd === "snapshot" && rest.length === 0) {
    return { command: "snapshot", payload: await call("game.snapshot") };
  }
  if (cmd === "perf" && rest.length === 0) {
    return {
      command: "perf",
      payload: await call(
        "perf.stats",
        options.reset ? { reset: true } : undefined,
      ),
    };
  }
  if (cmd === "crash" && rest.length === 0) {
    const payload =
      typeof options.file === "string"
        ? (JSON.parse(
            (
              await readBoundedFile(options.file, maximumFrame, "Crash report")
            ).toString("utf8"),
          ) as unknown)
        : await call("crash.latest");
    return { command: "crash", payload };
  }
  if (cmd === "rpc" && rest.length >= 1 && rest.length <= 2 && rest[0]) {
    const [method, input] = rest;
    const params: unknown =
      input === undefined
        ? undefined
        : JSON.parse(
            input === "-" ? await readStdinSource("RPC parameters") : input,
          );
    if (params !== undefined && !isObject(params)) {
      throw new Error("RPC parameters must be a JSON object");
    }
    return { command: "rpc", payload: await call(method, params) };
  }
  if (cmd === "screenshot") {
    if (rest.length) throw new Error(USAGE);
    const outPath = typeof options.out === "string" ? options.out : undefined;
    const includeUi = options.ui === true;
    return {
      command: "screenshot",
      payload: await call("screenshot.capture", {
        ...(outPath ? { path: outPath } : {}),
        include_ui: includeUi,
      }),
    };
  }
  if (cmd === "logs" && rest.length <= 1) {
    const limit = parseOptionalLimit(rest[0], 512);
    const cursor =
      typeof options.since === "string" ? Number(options.since) : undefined;
    const grep =
      typeof options.grep === "string" && options.grep.length > 0
        ? options.grep
        : undefined;
    const useReframework = options.reframework === true;
    if (
      cursor !== undefined &&
      (!Number.isSafeInteger(cursor) ||
        cursor < 0 ||
        !String(options.since).trim())
    ) {
      throw new Error("--since must be a nonnegative integer");
    }
    const matcher = (() => {
      if (!grep) return null;
      try {
        const re = new RegExp(grep, "i");
        return (text: string) => re.test(text);
      } catch {
        const lower = grep.toLowerCase();
        return (text: string) => text.toLowerCase().includes(lower);
      }
    })();
    if (useReframework) {
      if (cursor !== undefined) {
        throw new Error("--since cannot be combined with --reframework");
      }
      const status = (await call("status")) as Record<string, unknown>;
      const crashPath =
        typeof status.crash_report_path === "string"
          ? status.crash_report_path
          : undefined;
      if (!crashPath) {
        throw new Error("Could not locate game directory from status.crash_report_path");
      }
      const gameDir = path.dirname(path.dirname(path.dirname(path.dirname(crashPath))));
      const logPath = path.join(gameDir, "re2_framework_log.txt");
      const raw = await fs.readFile(logPath, "utf8");
      const allLines = raw.split(/\r?\n/);
      if (allLines.at(-1) === "") allLines.pop();
      const filtered = matcher ? allLines.filter((line) => matcher(line)) : allLines;
      const tail = filtered.slice(-(limit ?? 100));
      return {
        command: "logs",
        payload: {
          source: "re2_framework_log.txt",
          path: logPath,
          lines: tail,
        },
      };
    }
    const rawLogs = await call(
      "logs.tail",
      limit === undefined && cursor === undefined
        ? undefined
        : {
            ...(limit === undefined ? {} : { limit }),
            ...(cursor === undefined ? {} : { since_seq: cursor }),
          },
    );
    const payload =
      matcher && Array.isArray(rawLogs)
        ? rawLogs.filter(
            (entry) =>
              isObject(entry) && matcher(String(entry.message ?? "")),
          )
        : rawLogs;
    return {
      command: "logs",
      payload,
    };
  }
  if (cmd === "history" && rest.length <= 1) {
    const limit = parseOptionalLimit(rest[0], 32);
    return {
      command: "history",
      payload: await call("lua.history", limit ? { limit } : undefined),
    };
  }
  if (cmd === "result") {
    if (typeof options.file === "string" && rest.length === 0) {
      const payload = JSON.parse(
        (
          await readBoundedFile(
            options.file,
            maximumJobRecord,
            "Lua job record",
          )
        ).toString("utf8"),
      ) as unknown;
      return { command: "result", payload };
    }
    if (options.file === undefined && rest.length === 1 && rest[0]) {
      return {
        command: "result",
        payload: await call("lua.result", { job_id: rest[0] }),
      };
    }
    throw new Error("result requires either <job-id> or --file <path>");
  }
  if (cmd === "rerun" && rest.length <= 1) {
    const target = rest[0];
    let params: Record<string, unknown> | undefined;
    if (target) {
      const stripped = target.startsWith("#") ? target.slice(1) : target;
      if (/^\d+$/.test(stripped)) {
        params = { sequence: Number(stripped) };
      } else {
        params = { job_id: target };
      }
    }
    return {
      command: "rerun",
      payload: await submitAndWait("lua.rerun", params ?? {}, trace, call),
    };
  }
  if (cmd === "eval" || cmd === "lua") {
    const positional = rest;
    const metadata = {
      ...(typeof options.name === "string" ? { name: options.name } : {}),
      ...(typeof options.description === "string"
        ? { description: options.description }
        : {}),
    };
    const file = typeof options.file === "string" ? options.file : undefined;
    if (cmd === "lua") {
      if (!file || positional.length !== 0) throw new Error(USAGE);
      return {
        command: "lua",
        payload: await submitAndWait(
          "lua.eval",
          { source: await scriptSource(file), ...metadata },
          trace,
          call,
        ),
      };
    }
    if (!positional.length) throw new Error(USAGE);
    const source =
      positional.length === 1 && positional[0] === "-"
        ? await readStdinSource()
        : positional.join(" ");
    return {
      command: "eval",
      payload: await submitAndWait(
        "lua.eval",
        { source, ...metadata },
        trace,
        call,
      ),
    };
  }
  throw new Error(USAGE);
}

function formatHuman(command: string, payload: unknown): string {
  if (command === "trace") return JSON.stringify(payload, null, 2);
  if (command === "status" && isObject(payload)) {
    const bridge = payload.bridge_ready ? "Ready" : "Waiting";
    return [
      `Rustic Trainer v${String(payload.version ?? "?")} (build ${String(payload.build ?? "?")})`,
      `  PID: ${String(payload.pid ?? "?")}  |  Phase: ${String(payload.phase ?? "?")}  |  Bridge: ${bridge}  |  Log: ${String(payload.log_level ?? "?")}`,
      ...(payload.ui_inspection === true ? ["  UI inspection: supported"] : []),
    ].join("\n");
  }
  if (command === "ui" && isObject(payload) && Array.isArray(payload.nodes)) {
    return [
      `UI snapshot: ${String(payload.snapshot)}`,
      ...payload.nodes
        .filter(isObject)
        .filter(
          (node) => Array.isArray(node.actions) && node.actions.length > 0,
        )
        .map((node) => {
          const label =
            typeof node.label === "string" ? JSON.stringify(node.label) : "";
          const value =
            node.value == null ? "" : ` = ${JSON.stringify(node.value)}`;
          return `  ${node.id}  ${node.role} ${label}${value} [${node.actions}]`;
        }),
    ].join("\n");
  }
  if (command === "history" && Array.isArray(payload)) {
    if (payload.length === 0) return "No Lua requests in history.";
    const lines = ["  #   Time      Status     Duration  Lua Script"];
    for (const item of payload) {
      if (!isObject(item)) continue;
      const seq = `#${String(item.sequence ?? "?")}`.padEnd(4);
      const time = String(item.queued_at ?? "--:--:--").padEnd(9);
      const state = String(item.state ?? "?").padEnd(10);
      const ms =
        typeof item.elapsed_ms === "number"
          ? `${Math.round(item.elapsed_ms)} ms`
          : "—";
      lines.push(
        `  ${seq}${time} ${state} ${ms.padStart(7)}  ${String(item.name || item.source_preview || "")}`,
      );
    }
    return lines.join("\n");
  }
  if (
    command === "logs" &&
    isObject(payload) &&
    Array.isArray(payload.lines)
  ) {
    if (payload.lines.length === 0) return "No matching log lines.";
    return payload.lines.map((line) => String(line)).join("\n");
  }
  if (command === "logs" && Array.isArray(payload)) {
    if (payload.length === 0) return "No logs.";
    return payload
      .filter(isObject)
      .map(
        (entry) =>
          `[${String(entry.seq ?? "?")}] ${String(entry.level ?? "?")
            .toUpperCase()
            .padEnd(5)} ${String(entry.message ?? "")}`,
      )
      .join("\n");
  }
  if (isObject(payload) && typeof payload.job_id === "string") {
    const detail = isObject(payload.detail) ? payload.detail : {};
    const ms =
      typeof detail.elapsed_ms === "number"
        ? ` (${Math.round(detail.elapsed_ms)} ms)`
        : "";
    const lines = [`[${String(payload.state ?? "?")}] ${payload.job_id}${ms}`];
    if (typeof payload.trace_path === "string")
      lines.push(`Trace: ${payload.trace_path}`);
    if (typeof detail.stdout === "string" && detail.stdout.length > 0) {
      lines.push(`stdout:\n${detail.stdout}`);
    }
    if (detail.value !== undefined && detail.value !== null) {
      lines.push(`value:\n${JSON.stringify(detail.value, null, 2)}`);
    }
    if (detail.error !== undefined && detail.error !== null) {
      lines.push(`error:\n${JSON.stringify(detail.error, null, 2)}`);
    }
    return lines.join("\n");
  }
  return JSON.stringify(payload, null, 2);
}

async function main() {
  let humanOutput = Boolean(process.stdout.isTTY);

  try {
    const parsed = parseArgs({
      allowPositionals: true,
      options: {
        json: { type: "boolean" },
        pretty: { type: "boolean" },
        trace: { type: "boolean" },
        help: { type: "boolean", short: "h" },
        file: { type: "string" },
        job: { type: "string" },
        name: { type: "string" },
        description: { type: "string" },
        out: { type: "string" },
        package: { type: "string" },
        ui: { type: "boolean" },
        text: { type: "string" },
        number: { type: "string" },
        since: { type: "string" },
        grep: { type: "string" },
        reframework: { type: "boolean" },
        reset: { type: "boolean" },
      },
    });
    const options = parsed.values;
    humanOutput =
      options.pretty === true ||
      (options.json !== true && Boolean(process.stdout.isTTY));
    if (options.help === true) throw new Error(USAGE);
    const { command, payload } = await run(
      parsed.positionals,
      options.trace === true,
      options,
    );
    const out = humanOutput
      ? formatHuman(command, payload)
      : JSON.stringify(payload);
    process.stdout.write(`${out}\n`);
  } catch (error) {
    process.exitCode = error instanceof RpcError ? error.returnCode : 1;
    const detail =
      error instanceof RpcError ? error.detail : { message: String(error) };
    if (humanOutput) {
      const msg =
        isObject(detail) && typeof detail.message === "string"
          ? detail.message
          : JSON.stringify(detail, null, 2);
      const lines = [msg];
      if (isObject(detail) && typeof detail.job_id === "string")
        lines.push(`Job: ${detail.job_id}`);
      if (isObject(detail) && typeof detail.trace_path === "string") {
        lines.push(`Trace: ${detail.trace_path}`);
        if (isObject(detail.last_checkpoint)) {
          lines.push(
            `Last checkpoint: ${JSON.stringify(detail.last_checkpoint.label)}`,
          );
        } else if (typeof detail.trace_error === "string") {
          lines.push(`Trace read error: ${detail.trace_error}`);
        }
      }
      process.stderr.write(`${lines.join("\n")}\n`);
    } else {
      process.stdout.write(`${JSON.stringify({ error: detail })}\n`);
    }
  }
}

if (await isMainModule(import.meta.url)) await main();
