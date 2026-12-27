import { open, readdir } from "node:fs/promises";
import type { FileHandle } from "node:fs/promises";
import { join } from "node:path";
import { inflateRawSync, zstdDecompressSync } from "node:zlib";

const languages = ["en", "ja", "zhcn", "fr", "it", "de", "es", "ru", "ptbr"];
const entrySize = 48;
const maxBankSize = 32 * 1024 * 1024;

function pathHash(path: string): number {
  const bytes = Buffer.from(path, "utf16le");
  const rotate = (value: number, bits: number) => (value << bits) | (value >>> (32 - bits));
  const mix = (value: number) => Math.imul(rotate(Math.imul(value, 0xcc9e2d51), 15), 0x1b873593);
  let hash = 0xffffffff;
  let offset = 0;
  for (; offset + 4 <= bytes.length; offset += 4) {
    hash = Math.imul(rotate(hash ^ mix(bytes.readUInt32LE(offset)), 13), 5) + 0xe6546b64;
  }
  if (offset < bytes.length) hash ^= mix(bytes.readUInt16LE(offset));
  hash ^= bytes.length;
  hash = Math.imul(hash ^ (hash >>> 16), 0x85ebca6b);
  hash = Math.imul(hash ^ (hash >>> 13), 0xc2b2ae35);
  return (hash ^ (hash >>> 16)) >>> 0;
}

function key(low: number, high: number): string {
  return `${low.toString(16).padStart(8, "0")}:${high.toString(16).padStart(8, "0")}`;
}

function assetKey(path: string): string {
  return key(pathHash(path.toLowerCase()), pathHash(path.toUpperCase()));
}

async function readExactly(file: FileHandle, size: number, position: number): Promise<Buffer> {
  const bytes = Buffer.alloc(size);
  for (let offset = 0; offset < size;) {
    const { bytesRead } = await file.read(bytes, offset, size - offset, position + offset);
    if (!bytesRead) throw new Error("Unexpected end of PAK");
    offset += bytesRead;
  }
  return bytes;
}

async function archives(gameDir: string): Promise<string[]> {
  const entries = await readdir(gameDir, { withFileTypes: true });
  const patches = entries.filter((entry) => entry.isFile() && /^re_chunk_000\.pak\.patch_\d+\.pak$/.test(entry.name))
    .map((entry) => join(gameDir, entry.name)).sort().reverse();
  if (entries.some((entry) => entry.isFile() && entry.name === "re_chunk_000.pak")) {
    patches.push(join(gameDir, "re_chunk_000.pak"));
  }
  if (entries.some((entry) => entry.isDirectory() && entry.name === "dlc")) {
    const dir = join(gameDir, "dlc");
    const dlcs = (await readdir(dir, { withFileTypes: true }))
      .filter((entry) => entry.isFile() && entry.name.endsWith(".pak"))
      .map((entry) => join(dir, entry.name)).sort();
    patches.push(...dlcs);
  }
  if (patches.length === 0) throw new Error("No game PAKs found");
  return patches;
}

async function findAssets(gameDir: string, paths: string[], inspect: boolean) {
  const wanted = new Map(paths.map((path) => [assetKey(path), path]));
  const results = [];
  for (const archive of await archives(gameDir)) {
    const file = await open(archive, "r");
    try {
      const header = await readExactly(file, 16, 0);
      if (header.toString("ascii", 0, 4) !== "KPKA" || header.readUInt32LE(4) !== 4) continue;
      const count = header.readUInt32LE(8);
      if (!count || count > 2_000_000) continue;
      const table = await readExactly(file, count * entrySize, 16);
      for (let offset = 0; offset < table.length; offset += entrySize) {
        const hash = key(table.readUInt32LE(offset), table.readUInt32LE(offset + 4));
        const path = wanted.get(hash);
        if (path === undefined) continue;
        wanted.delete(hash);
        const position = Number(table.readBigUInt64LE(offset + 8));
        const stored = Number(table.readBigUInt64LE(offset + 16));
        const size = Number(table.readBigUInt64LE(offset + 24));
        const flags = table.readUInt32LE(offset + 32);
        const result = { path, archive, stored, size };
        if (!inspect) {
          results.push(result);
          continue;
        }
        if ((flags >>> 16) & 0xff) throw new Error("Encrypted entries are unsupported");
        if (stored > maxBankSize || size > maxBankSize) throw new Error("Audio metadata entry exceeds 32 MiB");
        const raw = await readExactly(file, stored, position);
        const method = flags & 0xf;
        const data = method === 0 ? raw : method === 1 ? inflateRawSync(raw, { maxOutputLength: maxBankSize })
          : method === 2 ? zstdDecompressSync(raw, { maxOutputLength: maxBankSize }) : undefined;
        if (!data) throw new Error(`Unsupported compression method ${method}`);
        results.push({ ...result, ...describeAudio(data) });
      }
    } finally {
      await file.close();
    }
    if (wanted.size === 0) break;
  }
  return results.sort((a, b) => paths.indexOf(a.path) - paths.indexOf(b.path));
}

function describeAudio(data: Buffer) {
  switch (data.toString("ascii", 0, 4)) {
    case "AKPK": {
      const languageBytes = data.readUInt32LE(12);
      const bankBytes = data.readUInt32LE(16);
      return { format: "AKPK", version: data.readUInt32LE(8), languageBytes, bankBytes,
        streams: data.readUInt32LE(28 + languageBytes + bankBytes) };
    }
    case "BKHD": {
      const chunks = [];
      for (let offset = 0; offset + 8 <= data.length;) {
        const type = data.toString("ascii", offset, offset + 4);
        const size = data.readUInt32LE(offset + 4);
        const start = offset + 8;
        const end = start + size;
        if (end > data.length) throw new Error(`Invalid ${type} length`);
        if (type === "HIRC") {
          const count = data.readUInt32LE(start);
          const types: Record<number, number> = {};
          let node = start + 4;
          for (let index = 0; index < count; index++) {
            if (node + 9 > end) throw new Error("Invalid HIRC object header");
            const kind = data[node];
            const length = data.readUInt32LE(node + 1);
            node += 5 + length;
            if (length < 4 || node > end) throw new Error("Invalid HIRC object length");
            types[kind] = (types[kind] ?? 0) + 1;
          }
          chunks.push({ type, size, count, types });
        } else {
          chunks.push({ type, size });
        }
        offset = end;
      }
      return { format: "BKHD", version: data.readUInt32LE(8), bankId: data.readUInt32LE(12),
        languageId: data.readUInt32LE(16), chunks };
    }
    default:
      throw new Error("Expected a Wwise BKHD bank or AKPK index");
  }
}

async function main(args: string[]) {
  const [command, first, second] = args;
  if (command === "hash" && first && !second) {
    console.log(assetKey(first.replaceAll("\\", "/")));
    return;
  }
  if ((command === "variants" || command === "inspect") && first && second && args.length === 3) {
    const path = second.replaceAll("\\", "/");
    const base = path.replace(/\.(en|ja|zhcn|fr|it|de|es|ru|ptbr)$/i, "");
    const paths = command === "variants" ? [base, ...languages.map((language) => `${base}.${language}`)] : [path];
    const results = await findAssets(first, paths, command === "inspect");
    if (!results.length) throw new Error(`Asset not found: ${path}`);
    console.log(JSON.stringify(results, null, 2));
    return;
  }
  throw new Error("Usage: pnpm exec tsx scripts/re4r-pak.ts hash <asset-path> | variants <game-dir> <asset-path> | inspect <game-dir> <asset-path>");
}

main(process.argv.slice(2)).catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
});
