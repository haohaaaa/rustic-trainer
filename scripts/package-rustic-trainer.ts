import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { execa } from "execa";
import trash from "trash";

const root = path.resolve(import.meta.dirname, "..");
const packageName = "rustic-trainer";
const manifest = path.join(root, "Cargo.toml");
const target = "x86_64-pc-windows-msvc";
const targetDirectory = path.join(root, "target");
const cargoOptions = ["--manifest-path", manifest, "--locked", "--offline"];
const args = new Set(process.argv.slice(2));
const validArgs = new Set(["--publish", "--nexus"]);
for (const arg of args) {
  if (!validArgs.has(arg)) {
    throw new Error("Usage: pnpm package [--publish] [--nexus]");
  }
}
const nexus = args.has("--nexus");
const publish = args.has("--publish") || nexus;

const { stdout } = await execa(
  "cargo",
  ["metadata", ...cargoOptions, "--no-deps", "--format-version", "1"],
  { cwd: root },
);
const metadata = JSON.parse(stdout) as {
  packages: Array<{ name: string; version: string; manifest_path: string }>;
};
const trainer = metadata.packages.find(({ name }) => name === packageName);
if (!trainer) throw new Error(`Cargo package not found: ${packageName}`);
const trainerRoot = path.dirname(trainer.manifest_path);

async function build(feature: "core" | "loader" | "pack-cli", bin?: string) {
  const baseTarget = publish
    ? path.join(targetDirectory, "publish")
    : targetDirectory;
  const buildTarget =
    feature === "core" ? baseTarget : path.join(baseTarget, `re4r-${feature}`);
  const cargoHome =
    process.env.CARGO_HOME ?? path.join(os.homedir(), ".cargo");
  const remapFlags = [
    `--remap-path-prefix=${root}=.`,
    `--remap-path-prefix=${cargoHome}=cargo`,
  ];
  const env = publish
    ? {
        ...process.env,
        RUSTFLAGS: [process.env.RUSTFLAGS, ...remapFlags]
          .filter(Boolean)
          .join(" "),
      }
    : process.env;
  await execa(
    "cargo",
    [
      "build",
      ...cargoOptions,
      "--release",
      ...(publish ? ["--config", 'profile.release.strip="symbols"'] : []),
      "--package",
      packageName,
      "--target",
      target,
      "--target-dir",
      buildTarget,
      "--no-default-features",
      "--features",
      feature,
      ...(bin ? ["--bin", bin] : []),
    ],
    { cwd: root, env, stdio: "inherit" },
  );
  return path.join(buildTarget, target, "release");
}

const dist = path.join(root, "dist");
const archiveName = nexus
  ? "Rustic-Trainer-nexus.zip"
  : publish
    ? "Rustic-Trainer-publish.zip"
    : "Rustic-Trainer.zip";
await fs.mkdir(dist, { recursive: true });
const staging = await fs.mkdtemp(path.join(await fs.realpath(dist), ".re4r-"));

try {
  const dll = "rustic_trainer.dll";
  const trainerData = path.join(
    staging,
    "reframework",
    "data",
    "rustic-trainer",
  );
  const core = path.join(trainerData, "core");
  const builtCore = await build("core");
  await fs.mkdir(core, { recursive: true });
  await fs.copyFile(
    path.join(builtCore, dll),
    path.join(core, "rustic_trainer_core.dll"),
  );
  if (!nexus) {
    const picker = "re4r-pack-picker.exe";
    await fs.copyFile(path.join(builtCore, picker), path.join(core, picker));
  }
  const builtLoader = await build("loader");
  const plugins = path.join(staging, "reframework", "plugins");
  await fs.mkdir(plugins, { recursive: true });
  await fs.copyFile(path.join(builtLoader, dll), path.join(plugins, dll));
  const autorun = path.join(staging, "reframework", "autorun");
  await fs.mkdir(autorun, { recursive: true });
  const script = "rustic_trainer_debug.lua";
  await fs.copyFile(
    path.join(trainerRoot, "lua", script),
    path.join(autorun, script),
  );

  const authoring = path.join(trainerData, "pack-authoring");
  await fs.mkdir(authoring, { recursive: true });
  if (!nexus) {
    const builtPackCli = await build("pack-cli", "re4r-pack");
    await fs.copyFile(
      path.join(builtPackCli, "re4r-pack.exe"),
      path.join(authoring, "re4r-pack.exe"),
    );
  }
  const templates = [
    "dependency",
    "options",
    "outfit",
    "parts",
    "patch",
    "resource",
  ];
  const authoringFiles = [
    "docs/character-outfit-v5-SPEC.md",
    "docs/character-outfit-v5.schema.json",
    "docs/pack-authoring-WORKFLOW.md",
    "docs/pack-authoring-cli-SPEC.md",
    "docs/pack-protocol-v3-SPEC.md",
    "docs/pack-protocol-v3.schema.json",
    "skills/re4r-pack-authoring/SKILL.md",
    "skills/re4r-pack-authoring/references/zh-CN.md",
    ...templates.flatMap((template) => [
      `examples/packs/${template}/pack.json`,
      `examples/packs/${template}/assets/placeholder.txt`,
    ]),
    "examples/packs/options/assets/alternate.txt",
  ];
  for (const file of authoringFiles) {
    const destination = path.join(authoring, file);
    await fs.mkdir(path.dirname(destination), { recursive: true });
    await fs.copyFile(path.join(trainerRoot, file), destination);
  }

  const localesDir = path.join(trainerData, "locales");
  const sourceLocalesDir = path.join(trainerRoot, "locales");
  await fs.mkdir(localesDir, { recursive: true });
  for (const entry of await fs.readdir(sourceLocalesDir)) {
    if (!entry.endsWith(".json")) continue;
    await fs.copyFile(
      path.join(sourceLocalesDir, entry),
      path.join(localesDir, entry),
    );
  }

  const lightShot = path.join(trainerRoot, "docs", "assets", "light-all.png");
  const darkShot = path.join(trainerRoot, "docs", "assets", "dark-all.png");
  const previewDest = path.join(staging, "screenshot.png");
  try {
    await execa(
      "ffmpeg",
      [
        "-v",
        "error",
        "-y",
        "-i",
        lightShot,
        "-i",
        darkShot,
        "-filter_complex",
        "hstack=inputs=2",
        previewDest,
      ],
      { cwd: staging },
    );
  } catch {
    await fs.copyFile(darkShot, previewDest);
  }

  const modInfo = [
    "name=Rustic Trainer",
    `version=${trainer.version}`,
    "description=In-game trainer and runtime mod pack manager for Resident Evil 4 Remake (REFramework + DX12). Press F2 to open.",
    "author=haohaaaa",
    "category=Utilities",
    "screenshot=screenshot.png",
    "",
  ].join("\r\n");
  await fs.writeFile(path.join(staging, "modinfo.ini"), modInfo, "utf8");

  const rootDocs: Array<[string, string]> = [
    ["README.md", "README.md"],
    ["README.zh-CN.md", "README.zh-CN.md"],
    ["LICENSE", "LICENSE"],
    [path.join("vendor", "reframework", "LICENSE"), "REFRAMEWORK-LICENSE.txt"],
  ];
  for (const [srcRel, dstName] of rootDocs) {
    await fs.copyFile(
      path.join(trainerRoot, srcRel),
      path.join(staging, dstName),
    );
  }

  const stagedArchive = path.join(staging, archiveName);
  await execa(
    "7z",
    [
      "a",
      "-tzip",
      "-mx=7",
      stagedArchive,
      "reframework",
      "modinfo.ini",
      "screenshot.png",
      "README.md",
      "README.zh-CN.md",
      "LICENSE",
      "REFRAMEWORK-LICENSE.txt",
    ],
    { cwd: staging },
  );
  await execa("7z", ["t", stagedArchive], { cwd: staging });
  await fs.rename(stagedArchive, path.join(dist, archiveName));
} finally {
  await trash(staging);
}

console.log(`dist/${archiveName}`);
