import { execFile } from "node:child_process";
import { randomUUID } from "node:crypto";
import {
  link,
  lstat,
  mkdir,
  rename,
  stat,
  unlink,
  writeFile,
} from "node:fs/promises";
import path from "node:path";
import { promisify } from "node:util";

const coreDir = "reframework/data/rustic-trainer/core";
const coreEntry = `${coreDir}/rustic_trainer_core.dll`;
const stageSuffix = `${coreDir}/rustic_trainer_core.next.dll`;
const pickerFile = "re4r-pack-picker.exe";
const localesEntry = "reframework/data/rustic-trainer/locales/*.json";
const execFileAsync = promisify(execFile);
const pendingError =
  "A core update is already staged. Run reload without --package to apply it.";

function assertValidStagingPath(target: string) {
  if (
    !path.isAbsolute(target) ||
    !path
      .normalize(target)
      .replaceAll("\\", "/")
      .toLowerCase()
      .endsWith(`/${stageSuffix}`)
  ) {
    throw new Error("Trainer returned an invalid core staging path.");
  }
}

async function assertNoPendingStage(target: string) {
  const pending = await lstat(target).catch((error: NodeJS.ErrnoException) => {
    if (error.code !== "ENOENT") throw error;
  });
  if (pending) throw new Error(pendingError);
}

async function extractFile(source: string, entry: string) {
  const { stdout } = await execFileAsync(
    "7z",
    ["e", "-tzip", "-so", "-spd", "--", source, entry],
    { encoding: "buffer", maxBuffer: 64 * 1024 * 1024, windowsHide: true },
  );
  return stdout;
}

function isWindowsExecutable(file: Buffer) {
  return file.length >= 64 && file.readUInt16LE(0) === 0x5a4d;
}

export async function stageCoreFromPackage(archive: string, target: string) {
  assertValidStagingPath(target);
  const source = path.resolve(archive);
  if (
    path.extname(source).toLowerCase() !== ".zip" ||
    !(await stat(source)).isFile()
  ) {
    throw new Error("Select the Rustic Trainer ZIP package.");
  }
  await assertNoPendingStage(target);
  const [dll, picker] = await Promise.all([
    extractFile(source, coreEntry),
    extractFile(source, `${coreDir}/${pickerFile}`),
  ]);
  if (!isWindowsExecutable(dll)) {
    throw new Error("The ZIP does not contain the Windows Trainer core.");
  }
  // Older Trainer ZIPs do not have a separate picker.
  if (picker.length > 0 && !isWindowsExecutable(picker)) {
    throw new Error("The ZIP contains an invalid Windows path picker.");
  }

  const directory = path.dirname(target);
  const temporary = path.join(directory, `.core-${randomUUID()}.tmp`);
  const temporaryPicker = path.join(directory, `.picker-${randomUUID()}.tmp`);
  try {
    await writeFile(temporary, dll, { flag: "wx" });
    if (picker.length > 0) {
      await writeFile(temporaryPicker, picker, { flag: "wx" });
      await rename(temporaryPicker, path.join(directory, pickerFile));
    }
    const localesDir = path.join(path.dirname(directory), "locales");
    await mkdir(localesDir, { recursive: true });
    await execFileAsync(
      "7z",
      [
        "e",
        "-tzip",
        "-aoa",
        "-y",
        `-o${localesDir}`,
        "--",
        source,
        localesEntry,
      ],
      { windowsHide: true },
    ).catch(() => {});
    // Publish only a complete file and leave any existing pending update intact.
    await link(temporary, target);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "EEXIST") {
      throw new Error(pendingError);
    }
    throw error;
  } finally {
    await unlink(temporary).catch(() => {});
    await unlink(temporaryPicker).catch(() => {});
  }
}
