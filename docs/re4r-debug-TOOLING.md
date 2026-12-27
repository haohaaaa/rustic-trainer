# Rustic Trainer debug `TOOLING`

Run commands from the repository root. In Trainer → **Debug**, enable **Enable local JSON-RPC**. Use `--silent --json` for machine-readable output. Request formats, error codes and lifecycle rules are in the [debug `TOPIC_SPEC`](re4r-debug-SPEC.md).

| Task                                                                             | Entry point                                                                                 |
| -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| Discover the active build, game PID, core generation and available features      | `status`, `--help`                                                                          |
| Inspect the current game state before a test                                     | `snapshot`                                                                                  |
| Run a game SDK probe with a captured result                                      | `eval`, `lua`, `result`, `history`, `rerun`, `saved`                                        |
| Open and drive the Trainer window                                                | `ui show`, `ui tree`, `ui click`, `ui set`, `ui hide`                                       |
| Capture the frame with or without the Trainer                                    | `screenshot`, `screenshot --ui`                                                             |
| Read recent diagnostics or investigate an interrupted probe                      | `logs`, `crash`, `--trace`, `trace --file`                                                  |
| Inspect a stalled process or analyze a Windows dump outside the game             | [Native debugging for agents](#native-debugging-for-agents)                                 |
| Decompile binaries headlessly or inspect live process memory with external tools | [Headless RE and memory tools](#headless-re-and-memory-tools), [REA](#rea)                  |
| Compare elapsed time before and after a change                                   | `perf`, `perf --reset`                                                                      |
| Check addresses, pointer chains and signatures                                   | `rpc mem.read`, `rpc mem.aob_scan`                                                          |
| Test a rebuilt core in the same game session                                     | `dev` (or `package` + `reload --package`)                                         |
| Find API signatures, original code and runnable examples                         | [Source and SDK references](re4r-debug-REFERENCE.md#source-and-sdk-references), [REA](#rea) |

## Local Lua debugger

```powershell
pnpm --silent debug --json status
pnpm --silent debug --json eval 'return 1 + 1'
pnpm --silent debug --json lua --file .\probe.lua --name 'Player position'
pnpm --silent debug --json history 10
pnpm --silent debug --json result '<job-id>'
pnpm --silent debug --json result --file '<jobs_dir>/<job-id>.json'
pnpm --silent debug --json rerun '#7'
pnpm --silent debug --json saved save --job '<job-id>' --name 'Player position'
pnpm --silent debug --json saved run '<script-id>'
```

Use `saved list`, `saved get <id>`, `saved save --name <name> --file <path>`, `saved update <id>` and `saved delete <id>` to manage saved scripts. Check the job outcome and current game state before retrying after a timeout.

## Runtime snapshots, memory and performance

```powershell
pnpm --silent debug --json snapshot
'{"pattern":"4D 5A ?? 00","limit":1}' | pnpm --silent debug --json rpc mem.aob_scan -
'{"address":"<module_base>","size":24,"format":"hex"}' | pnpm --silent debug --json rpc mem.read -
pnpm --silent debug --json perf --reset
```

For performance comparisons, collect windows in the same scene with the same settings before and after reload. Use the address returned by the scan before calling `mem.read`.

## Logs, crash reports and trace checkpoints

Use **Trainer log level** on the Debug tab to control structured logs. Start a new log cursor when the core generation changes. Check `re2_framework_log.txt` in the game directory for plugin loading, signature lookup and rendering errors.

```powershell
pnpm --silent debug --json logs 100 --since 23
pnpm --silent debug logs 80 --grep ActionVoice
pnpm --silent debug logs 120 --reframework --grep DialogueVoice
pnpm smoke                    # status -> pnpm dev -> snapshot -> read-only probe -> error log check
pnpm smoke --no-dev           # verify running Core without rebuilding
pnpm --silent debug --json crash
pnpm --silent debug --json crash --file '<crash_report_path>'
pnpm --silent debug --json --trace lua --file .\probe.lua
pnpm --silent debug --json trace --file '<trace_path>'
```

Place `checkpoint("before ...")` and `checkpoint("after ...")` around native SDK calls when reproducing a hang or exit. Use the offline trace and the crash report to distinguish a failed call from a request whose result is unknown.

For an example that records checkpoints around a native query, use the [terrain raycast probe](#terrain-raycast-probe). Direct JSON-RPC clients can set `"trace": true` on `lua.eval` or `lua.rerun`. See the [trace contract](re4r-debug-SPEC.md#logs-crash-reports-and-trace-checkpoints) for persistence and limits.

## Native debugging for agents

Use `debug` for game state, Lua probes, UI actions and screenshots. External Windows debuggers give an agent access to native execution state even when the Trainer pipe is unresponsive or the game has exited. Record the game PID, build, core generation and last Lua checkpoint while they are available. Keep those identifiers with any debugger output so it can be matched to the reproduction.

**CDB from PowerShell.** Microsoft Console Debugger runs directly from the agent's terminal and returns text output. Install the **Debugging Tools for Windows** component of the Windows SDK on machines that lack it. The x64 tool can be invoked by its SDK path. [Microsoft debugger installation](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/debugger-download-tools)

```powershell
$cdb = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Debuggers\x64\cdb.exe'
& $cdb -version

# Replace 12345 with the verified target PID. Inspect modules, thread stacks and registers.
& $cdb -pv -p 12345 -c 'lm; ~* k; r; q'

# Verify a regular attach and leave the game running.
& $cdb -pd -p 12345 -c 'k; r; qd'

# Analyze a captured dump with the symbol directory from the matching build.
& $cdb -z 'D:\dumps\re4-crash.dmp' -y 'D:\symbols\rustic-trainer' -c '!analyze -v; kv; q'
```

`-pv` briefly suspends the target's threads for inspection. For breakpoints or stepping, use a normal attach with `-pd -p <PID>` and end it with `qd` to leave the program running. Resume or detach before sending game commands through `debug`. Without a matching PDB, CDB can still show module-relative stack frames, registers, disassembly and available exports. Keep the Loader and Core DLLs with their exact PDBs for source-level diagnosis. Packaging uses the stripped release profile. The loader uses a generation-specific shadow DLL, so confirm the symbols for the module actually loaded before relying on source frames after reload. [CDB attach documentation](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/debugging-a-user-mode-process-using-cdb) · [Quit and detach](https://learn.microsoft.com/en-us/windows-hardware/drivers/debuggercmds/qd--quit-and-detach-) · [Release profile](../Cargo.toml) · [Loader](../src/loader.rs)

**ProcDump for capturing the failure.** Use the Sysinternals tool when the process exits too quickly to capture manually, or to collect a dump automatically when a supported hang condition occurs. It can run from Microsoft's ZIP or be installed from the Scoop `sysinternals` bucket as `sysinternals/procdump`. A process that is still present can also be dumped manually with Task Manager. Keep the resulting `.dmp` with `crash-latest.json` and the Lua trace when available. [ProcDump documentation](https://learn.microsoft.com/en-us/sysinternals/downloads/procdump) · [Task Manager dump capture](https://learn.microsoft.com/en-us/troubleshoot/windows-server/support-tools/support-tools-task-manager)

## Headless RE and memory tools

When `debug` (`mem.read` / `mem.aob_scan`) or [REA](#rea) needs complementary local CLI or MCP tooling, prefer headless/CLI tools over heavy GUIs.

### Native binaries (C / C++ / Rust)

- **Rizin (`rizin`) & `rz-ghidra` — lightweight CLI binary analysis & decompilation.** Fast native C framework for PE/DLL inspection, xrefs, disassembly, and patching without Java/GUI overhead. Run single-shot commands for agents with `-q -c`:

```powershell
rizin -q -c 'aaa; aflj' path\to\target.dll
```

If `rz-ghidra` is installed (C++ Ghidra decompiler plugin, no Java required), use `pdgj` inside `rizin` for JSON pseudocode output (`pdg` for readable C).

- **`llvm-objdump` / `objdump` — fast CLI disassembly & headers.** Prefer `llvm-objdump` (LLVM) for Windows PE/COFF, PDB symbols, Rust/Clang binaries, and multi-arch targets; `objdump` (MinGW) is available for GNU/MinGW builds.
- **UPX (`upx`) & `file` — packer inspection & unpacking.** Identify packed executables (`file`) and unpack UPX-compressed binaries (`upx -d`).
- **LLDB (`lldb`) / GDB (`gdb`) — CLI debugging fallback.** When Windows SDK `cdb.exe` is not installed, `lldb` (LLVM) or `gdb` (MinGW) can attach to a PID or inspect dumps from PowerShell (`lldb -p <PID> -b -o "bt all" -o "detach"`).
- **x64dbg / x32dbg — Windows interactive & MCP debugging.** For autonomous agent control (breakpoints, stepping, register/memory inspection), pair with an x64dbg MCP plugin such as `duty1g/x64dbg-mcp-server`.
- **Frida (`frida` / `frida-ps` / `frida-trace`) — runtime memory scanning & hooking.** Useful for dynamic memory reads/writes, AOB scanning, and function hooks without Cheat Engine; can be driven via REA's Frida tools, standalone `frida-tools` CLI, or `0xhackerfren/frida-game-hacking-mcp`.

### Managed assemblies (C# / .NET)

- **`ilspycmd` — headless C# decompiler CLI.** Decompiles managed `.dll`/`.exe` assemblies directly into `.cs` source trees for agent inspection (`ilspycmd -p -o <out_dir> <assembly.dll>`).
- **dnSpyEx (`dnSpy`) — .NET debugger & IL editor.** Interactive fallback when you need to set breakpoints in managed code, inspect live objects, or patch IL instructions directly.

### Installation on Windows

```powershell
# Core native & managed RE tools via Scoop (requires `main` and `extras` buckets)
scoop install rizin llvm mingw upx file x64dbg dnspyex

# Global Frida CLI (`frida`, `frida-ps`, `frida-trace`, etc.) via uv
uv tool install frida-tools

# Headless C# decompiler CLI via .NET SDK
dotnet tool install -g ilspycmd
```

To install prebuilt `rz-ghidra` on Windows **without compiling or installing Java**, download the official `Cutter` release built on the same Rizin version (e.g. `Cutter v2.5.0` for `Rizin 0.9.1`) and copy these files into your Scoop Rizin directory:

- `lib\rizin\plugins\core_ghidra.dll` → `~\scoop\apps\rizin\current\lib\rizin\plugins\`
- `lib\rizin\plugins\rz_ghidra_sleigh\` → `~\scoop\apps\rizin\current\lib\rizin\plugins\`
- `z.dll` → `~\scoop\apps\rizin\current\bin\`

Then set the user environment variable `SLEIGHHOME` so `pdgs` / `pdg` / `pdgj` can locate Sleigh language definitions (including when invoked via REA's `execute_rizin_command`):

```powershell
[Environment]::SetEnvironmentVariable("SLEIGHHOME", "$env:USERPROFILE\scoop\apps\rizin\current\lib\rizin\plugins\rz_ghidra_sleigh", "User")
rizin -q -c 'pdgs' | Select-String 'x86:LE:64:default'
```

Alternatively, to build and install `rz-ghidra` from source for Scoop's `rizin` (no Java required; adjust the `rizin` version path if updated):

```powershell
git clone --recursive https://github.com/rizinorg/rz-ghidra.git
cmake -S rz-ghidra -B rz-ghidra/build -G Ninja `
  -DCMAKE_PREFIX_PATH="$env:USERPROFILE\scoop\apps\rizin\current" `
  -DCMAKE_INSTALL_PREFIX="$env:USERPROFILE\.local"
cmake --build rz-ghidra/build
cmake --install rz-ghidra/build
```

## Agent UI inspection

```powershell
pnpm --silent debug --json ui show
$trainerUi = pnpm --silent debug --json ui tree | ConvertFrom-Json
$trainerStats = $trainerUi.nodes | Where-Object { $_.label -eq 'Stats' -and $_.actions -contains 'click' } | Select-Object -First 1
pnpm --silent debug --json ui click $trainerUi.snapshot $trainerStats.id
pnpm --silent debug --pretty ui tree
pnpm --silent debug --json ui hide
```

For a smoke test, open **Stats**, change and restore an editable value, verify through a fresh tree, and compare a screenshot with the UI included.

## Screenshots

Use `screenshot` for the game frame, or `screenshot --ui` to include the Trainer overlay. Use `--out <path.png>` to choose the output location. Lua callers can use the [capture and polling interface](re4r-debug-SPEC.md#screenshots).

## SDK exports

从 REFramework → **DeveloperTools → Object Explorer** 查看当前版本，或用 **Dump SDK** 和 **Dump il2cpp json Only** 生成导出。结合类、重载、静态或实例调用、参数和返回值核对签名。

导出的文件可复制到仓库根目录 `temp/` 下供本地检索（已被 `.gitignore` 忽略，无需提交）：

- `temp/il2cpp_dump.json`（完整 TDB / IL2CPP JSON）
- `temp/sdk_ida/`（`chainsaw/`、`via/`、`share/` 等 C++ 头文件）
- `temp/Enums_Internal.hpp`（枚举定义与数值）

```powershell
Test-Path temp/il2cpp_dump.json, temp/sdk_ida, temp/Enums_Internal.hpp
```

导出位置和本地参考仓库见 [SDK 与本地检出](re4r-debug-REFERENCE.md#sdk-与本地检出)。

## REA

Use REA with the matching DLL or executable when source and TDB metadata leave behavior unresolved. For an archived release, record the build and file hash and preserve the original when making an analysis copy. This repository does not require a standalone Ghidra or Java installation for REA: use `execute_rizin_command` (or `cutter_command` for an active Cutter session) backed by `rizin` and `rz-ghidra` (with `SLEIGHHOME` pointing to `rz_ghidra_sleigh`) to inspect strings, xrefs, disassembly, and decompiled pseudocode:

- Find leads: `aaa; iz~keyword; axt <addr>`
- Function metadata, disassembly, and call graph: `afi`, `pdf`, `agcj`
- Decompile with `rz-ghidra`: `pdg` (readable C) or `pdgj` (JSON)

## Core hot reload

Use `pnpm package` from the repository root to build the archive. The [reload command](DEVELOPMENT.md#build-package-and-hot-reload) stages its Core. The [`WORKFLOW` development loop](rustic-trainer-WORKFLOW.md#development-loop) describes what to recheck after the Core changes.

## Terrain raycast probe

To diagnose a missing terrain hit, run this read-only probe from the repository root while in a playable scene. It casts the same ray with the default filter and `TerrainAll`, returning the contact count and nearest hit for each. `--trace` records checkpoints before and after each `castRay` call. [Lua probe](../lua/reference/terrain-raycast.lua) · [Trainer terrain query](../src/game/world.rs)

```powershell
pnpm --silent debug --json --trace lua --file lua/reference/terrain-raycast.lua
```
