import { execFile } from "node:child_process";
import { randomUUID } from "node:crypto";
import {
  copyFile,
  link,
  lstat,
  mkdir,
  readdir,
  readFile,
  rename,
  stat,
  unlink,
  writeFile,
} from "node:fs/promises";
import net from "node:net";
import path from "node:path";
import { parseArgs, promisify } from "node:util";

const execFileAsync = promisify(execFile);
const repoRoot = path.resolve(import.meta.dirname, "..");
const targetTriple = "x86_64-pc-windows-msvc";
const pipePath = "\\\\.\\pipe\\rustic-trainer-debug";
const cacheFile = path.join(repoRoot, "dist", ".re4r-dev.json");
const pickerFile = "re4r-pack-picker.exe";

interface RpcStatus {
  pid?: number;
  crash_report_path?: string;
  reload?: {
    generation?: number;
    state?: string;
    previous_unloaded?: boolean;
    staging_path?: string;
  };
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

async function rpc(method: string, params?: unknown): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const socket = net.createConnection(pipePath);
    let buffer = "";
    const timer = setTimeout(() => {
      socket.destroy();
      reject(new Error(`RPC timeout calling ${method}`));
    }, 5_000);

    socket.once("error", (err) => {
      clearTimeout(timer);
      reject(err);
    });
    socket.once("connect", () => {
      const req = JSON.stringify({
        jsonrpc: "2.0",
        id: 1,
        method,
        ...(params !== undefined ? { params } : {}),
      });
      socket.write(`${req}\n`);
    });
    socket.on("data", (chunk) => {
      buffer += chunk.toString("utf8");
      const newline = buffer.indexOf("\n");
      if (newline === -1) return;
      clearTimeout(timer);
      socket.end();
      try {
        const msg = JSON.parse(buffer.slice(0, newline)) as {
          result?: unknown;
          error?: { message?: string };
        };
        if (msg.error) {
          reject(new Error(msg.error.message ?? "RPC error"));
        } else {
          resolve(msg.result);
        }
      } catch (err) {
        reject(err);
      }
    });
  });
}

async function tryStatus(): Promise<RpcStatus | null> {
  try {
    const res = await rpc("status");
    return isObject(res) ? (res as RpcStatus) : null;
  } catch {
    return null;
  }
}

async function resolveTrainerDataDir(
  explicitGameDir?: string,
  liveStatus?: RpcStatus | null,
): Promise<string> {
  if (explicitGameDir) {
    const resolved = path.resolve(explicitGameDir);
    const candidate = resolved.toLowerCase().endsWith("rustic-trainer")
      ? resolved
      : path.join(resolved, "reframework", "data", "rustic-trainer");
    await saveCachedDataDir(candidate);
    return candidate;
  }

  const staging = liveStatus?.reload?.staging_path;
  if (typeof staging === "string" && staging.length > 0) {
    const dataDir = path.dirname(path.dirname(staging));
    await saveCachedDataDir(dataDir);
    return dataDir;
  }

  try {
    const raw = JSON.parse(await readFile(cacheFile, "utf8")) as {
      dataDir?: string;
    };
    if (
      raw.dataDir &&
      (await stat(raw.dataDir)
        .then((s) => s.isDirectory())
        .catch(() => false))
    ) {
      return raw.dataDir;
    }
  } catch {
    // ignore missing cache
  }

  const commonRoots = [
    "D:\\SteamLibrary\\steamapps\\common\\RESIDENT EVIL 4  BIOHAZARD RE4",
    "C:\\Program Files (x86)\\Steam\\steamapps\\common\\RESIDENT EVIL 4  BIOHAZARD RE4",
    "E:\\SteamLibrary\\steamapps\\common\\RESIDENT EVIL 4  BIOHAZARD RE4",
  ];
  for (const gameRoot of commonRoots) {
    const candidate = path.join(
      gameRoot,
      "reframework",
      "data",
      "rustic-trainer",
    );
    if (
      await stat(candidate)
        .then((s) => s.isDirectory())
        .catch(() => false)
    ) {
      await saveCachedDataDir(candidate);
      return candidate;
    }
  }

  throw new Error(
    "Could not locate reframework/data/rustic-trainer. Start the game with Debug RPC enabled or pass --game-dir <path>.",
  );
}

async function saveCachedDataDir(dataDir: string) {
  await mkdir(path.dirname(cacheFile), { recursive: true });
  await writeFile(
    cacheFile,
    `${JSON.stringify({ dataDir }, null, 2)}\n`,
    "utf8",
  );
}

async function syncLocales(dataDir: string): Promise<number> {
  const sourceDir = path.join(repoRoot, "locales");
  const targetDir = path.join(dataDir, "locales");
  await mkdir(targetDir, { recursive: true });
  let count = 0;
  for (const entry of await readdir(sourceDir)) {
    if (!entry.endsWith(".json")) continue;
    await copyFile(path.join(sourceDir, entry), path.join(targetDir, entry));
    count += 1;
  }
  return count;
}

async function buildDevCore(): Promise<{
  elapsedMs: number;
  builtDir: string;
}> {
  const started = Date.now();
  await execFileAsync(
    "cargo",
    [
      "build",
      "--manifest-path",
      path.join(repoRoot, "Cargo.toml"),
      "--locked",
      "--offline",
      "--package",
      "rustic-trainer",
      "--target",
      targetTriple,
      "--no-default-features",
      "--features",
      "core",
    ],
    { cwd: repoRoot, maxBuffer: 16 * 1024 * 1024, windowsHide: true },
  );
  return {
    elapsedMs: Date.now() - started,
    builtDir: path.join(repoRoot, "target", targetTriple, "debug"),
  };
}

async function deployAndReload(
  dataDir: string,
  builtDir: string,
  liveStatus: RpcStatus | null,
): Promise<{ mode: "hot-reload" | "offline-install"; status?: RpcStatus }> {
  const coreDir = path.join(dataDir, "core");
  await mkdir(coreDir, { recursive: true });
  const builtDll = path.join(builtDir, "rustic_trainer.dll");
  const builtPicker = path.join(builtDir, pickerFile);

  if (
    await stat(builtPicker)
      .then((s) => s.isFile())
      .catch(() => false)
  ) {
    const tmpPicker = path.join(coreDir, `.picker-${randomUUID()}.tmp`);
    await copyFile(builtPicker, tmpPicker);
    await rename(tmpPicker, path.join(coreDir, pickerFile));
  }

  if (!liveStatus || typeof liveStatus.pid !== "number" || !liveStatus.reload) {
    const tmpCore = path.join(coreDir, `.core-${randomUUID()}.tmp`);
    await copyFile(builtDll, tmpCore);
    await rename(tmpCore, path.join(coreDir, "rustic_trainer_core.dll"));
    return { mode: "offline-install" };
  }

  const stagingPath =
    liveStatus.reload.staging_path ??
    path.join(coreDir, "rustic_trainer_core.next.dll");
  const pending = await lstat(stagingPath).catch((e: NodeJS.ErrnoException) => {
    if (e.code !== "ENOENT") throw e;
    return null;
  });
  if (pending) {
    await unlink(stagingPath).catch(() => {});
  }

  const tmpCore = path.join(coreDir, `.core-${randomUUID()}.tmp`);
  try {
    await copyFile(builtDll, tmpCore);
    await link(tmpCore, stagingPath);
  } finally {
    await unlink(tmpCore).catch(() => {});
  }

  const oldGen = liveStatus.reload.generation ?? 0;
  try {
    await rpc("trainer.reload");
  } catch {
    // pipe may disconnect during swap
  }

  const deadline = Date.now() + 15_000;
  while (Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 100));
    const after = await tryStatus();
    if (!after?.reload) continue;
    if (after.pid !== liveStatus.pid) {
      throw new Error("Game PID changed during reload.");
    }
    if (
      after.reload.state === "active" &&
      (after.reload.generation ?? 0) > oldGen
    ) {
      return { mode: "hot-reload", status: after };
    }
    if (
      [
        "candidate_rejected",
        "cleanup_timed_out",
        "rolled_back",
        "start_failed",
      ].includes(String(after.reload.state))
    ) {
      throw new Error(`Trainer reload failed: ${after.reload.state}`);
    }
  }
  throw new Error("Timed out waiting for Trainer reload to become active.");
}

async function runOnce(opts: {
  gameDir?: string;
  localesOnly?: boolean;
  json?: boolean;
}) {
  const liveStatus = await tryStatus();
  const dataDir = await resolveTrainerDataDir(opts.gameDir, liveStatus);
  const syncedLocales = await syncLocales(dataDir);

  if (opts.localesOnly) {
    const payload = {
      ok: true,
      action: "locales-sync",
      dataDir,
      syncedLocales,
      gameRunning: Boolean(liveStatus?.pid),
    };
    if (opts.json) {
      console.log(JSON.stringify(payload));
    } else {
      console.log(
        `[dev] Synced ${syncedLocales} locale files -> ${dataDir}`,
      );
    }
    return;
  }

  const { elapsedMs, builtDir } = await buildDevCore();
  const result = await deployAndReload(dataDir, builtDir, liveStatus);
  const payload = {
    ok: true,
    action: result.mode,
    buildMs: elapsedMs,
    dataDir,
    syncedLocales,
    generation: result.status?.reload?.generation ?? null,
    pid: result.status?.pid ?? null,
  };
  if (opts.json) {
    console.log(JSON.stringify(payload));
  } else if (result.mode === "hot-reload") {
    console.log(
      `[dev] Built dev Core in ${(elapsedMs / 1000).toFixed(2)}s, synced ${syncedLocales} locales, hot-reloaded (gen ${payload.generation}, pid ${payload.pid})`,
    );
  } else {
    console.log(
      `[dev] Built dev Core in ${(elapsedMs / 1000).toFixed(2)}s, synced ${syncedLocales} locales -> ${dataDir} (game offline; ready for next launch)`,
    );
  }
}

const parsed = parseArgs({
  allowPositionals: true,
  options: {
    json: { type: "boolean" },
    "game-dir": { type: "string" },
    "locales-only": { type: "boolean" },
    help: { type: "boolean", short: "h" },
  },
});

if (parsed.values.help) {
  console.log(
    [
      "Usage: pnpm dev [options]",
      "      --locales-only   Sync locales/*.json without rebuilding Rust",
      "      --game-dir <p>   Override game root or rustic-trainer data dir",
      "      --json           Print JSON output",
    ].join("\n"),
  );
  process.exit(0);
}

await runOnce({
  gameDir: parsed.values["game-dir"],
  localesOnly: parsed.values["locales-only"],
  json: parsed.values.json,
});
