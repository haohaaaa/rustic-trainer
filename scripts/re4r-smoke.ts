import { execFile } from "node:child_process";
import path from "node:path";
import { parseArgs, promisify } from "node:util";

const execFileAsync = promisify(execFile);
const repoRoot = path.resolve(import.meta.dirname, "..");

interface StatusPayload {
  pid?: number;
  phase?: string;
  bridge_ready?: boolean;
  reload?: {
    generation?: number;
    state?: string;
    previous_unloaded?: boolean;
  };
}

interface SnapshotPayload {
  phase?: string;
  chapter_id?: number;
  stage_id?: number;
  player?: { present?: boolean; kind_id?: number };
}

interface EvalPayload {
  state?: string;
  detail?: { value?: unknown; error?: unknown };
}

interface LogEntry {
  seq?: number;
  level?: string;
  message?: string;
}

const tsxCli = path.join(repoRoot, "node_modules", "tsx", "dist", "cli.mjs");

async function runDebugJson(args: string[]): Promise<unknown> {
  const script = path.join(repoRoot, "scripts", "re4r-debug.ts");
  const { stdout } = await execFileAsync(
    process.execPath,
    [tsxCli, script, "--json", ...args],
    {
      cwd: repoRoot,
      maxBuffer: 8 * 1024 * 1024,
    },
  );
  return JSON.parse(stdout);
}

async function runDev(): Promise<string> {
  const script = path.join(repoRoot, "scripts", "re4r-dev.ts");
  const { stdout } = await execFileAsync(process.execPath, [tsxCli, script], {
    cwd: repoRoot,
    maxBuffer: 8 * 1024 * 1024,
  });
  return stdout.trim();
}

async function main() {
  const { values } = parseArgs({
    options: {
      "no-dev": { type: "boolean" },
      json: { type: "boolean" },
      help: { type: "boolean", short: "h" },
    },
    strict: true,
  });

  if (values.help) {
    console.log(
      [
        "Usage: pnpm smoke [--no-dev] [--json]",
        "  1. Confirm live game & Debug RPC bridge are ready",
        "  2. Run `pnpm dev` hot-reload (unless --no-dev)",
        "  3. Check live snapshot and run a read-only Lua probe",
        "  4. Verify no error-level entries in recent Trainer logs",
      ].join("\n"),
    );
    return;
  }

  const before = (await runDebugJson(["status"])) as StatusPayload;
  if (!before.pid || !before.bridge_ready) {
    throw new Error(
      `Game Debug bridge not ready (pid=${String(before.pid)}, bridge_ready=${String(before.bridge_ready)}).`,
    );
  }

  let devOutput: string | undefined;
  let after = before;
  if (!values["no-dev"]) {
    devOutput = await runDev();
    after = (await runDebugJson(["status"])) as StatusPayload;
    if (
      after.pid !== before.pid ||
      (after.reload?.generation ?? 0) <= (before.reload?.generation ?? 0) ||
      after.reload?.state !== "active"
    ) {
      throw new Error(
        `Hot-reload check failed: before=${JSON.stringify(before.reload)} after=${JSON.stringify(after.reload)}`,
      );
    }
  }

  const snapshot = (await runDebugJson(["snapshot"])) as SnapshotPayload;
  const probe = (await runDebugJson([
    "eval",
    "return 1 + 1",
  ])) as EvalPayload;
  if (probe.state !== "succeeded" || probe.detail?.value !== 2) {
    throw new Error(`Read-only Lua probe failed: ${JSON.stringify(probe)}`);
  }

  const logs = (await runDebugJson(["logs", "100"])) as LogEntry[];
  const errorLogs = Array.isArray(logs)
    ? logs.filter((e) => String(e.level ?? "").toLowerCase() === "error")
    : [];

  const summary = {
    ok: errorLogs.length === 0,
    pid: after.pid,
    generation: after.reload?.generation ?? null,
    previous_unloaded: after.reload?.previous_unloaded ?? null,
    phase: snapshot.phase ?? null,
    chapter_id: snapshot.chapter_id ?? null,
    stage_id: snapshot.stage_id ?? null,
    player_kind_id: snapshot.player?.kind_id ?? null,
    probe_ok: true,
    error_log_count: errorLogs.length,
    ...(errorLogs.length > 0 ? { errors: errorLogs.slice(-5) } : {}),
    ...(devOutput ? { dev: devOutput } : {}),
  };

  if (values.json) {
    console.log(JSON.stringify(summary, null, 2));
  } else {
    console.log(
      [
        `[smoke] ${summary.ok ? "PASS" : "FAIL"} pid=${summary.pid} gen=${summary.generation} unloaded=${summary.previous_unloaded}`,
        `[smoke] scene=${summary.chapter_id}/${summary.stage_id} phase=${summary.phase} player=${summary.player_kind_id} probe=ok`,
        ...(devOutput ? [`[smoke] ${devOutput}`] : []),
        `[smoke] error_logs=${summary.error_log_count}`,
        ...errorLogs
          .slice(-5)
          .map((e) => `  [${e.seq}] ${e.level}: ${e.message}`),
      ].join("\n"),
    );
  }

  if (!summary.ok) {
    process.exitCode = 1;
  }
}

main().catch((err) => {
  console.error(`[smoke] FAIL: ${err instanceof Error ? err.message : String(err)}`);
  process.exitCode = 1;
});
