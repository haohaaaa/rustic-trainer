# Rustic Trainer debug `TOPIC_SPEC`

This document defines the observable local Debug interface. See [debug `TOOLING`](re4r-debug-TOOLING.md) for commands and the [`WORKFLOW`](rustic-trainer-WORKFLOW.md) for the order of verification.

## Local endpoint and request format

The **Enable local JSON-RPC** switch defaults to off, restores its saved value on startup, and is managed by **Save config**, **Reload config** and **Reset config**. The endpoint is local to the current Windows logon.

The endpoint is `\\.\pipe\rustic-trainer-debug`. Send one newline-delimited JSON-RPC 2.0 request with an ID per connection and close it after reading the reply. `rpc <method> -` reads an object of parameters from stdin. [CLI implementation](../scripts/re4r-debug.ts) · [RPC dispatch](../src/debug/mod.rs)

| Capability                 | Methods and parameters                                                                                                                                                       |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Status, logs, crashes      | `status`, `logs.tail` (`limit`, `since_seq`), `crash.latest`                                                                                                                 |
| Runtime checks and timings | `game.snapshot`, `perf.stats` (`reset`), `mem.read`, `mem.aob_scan`                                                                                                          |
| Lua execution and history  | `lua.eval` (`source`, optional `name`, `description`, `trace`), `lua.result` (`job_id`), `lua.history`, `lua.rerun`                                                          |
| Saved Lua                  | `lua.saved.list`, `lua.saved.get`, `lua.saved.save`, `lua.saved.update`, `lua.saved.delete`, `lua.saved.run`. Operations use `id` or accept `source` / `job_id` when saving. |
| Trainer UI and screenshots | `ui.show`, `ui.hide`, `ui.tree`, `ui.click`, `ui.set`, `screenshot.capture` (`path`, `include_ui`)                                                                           |
| Reload                     | `trainer.reload`. See [Core reload](#core-reload) for package updates and the CLI result.                                                                                    |

## Core reload

The **Debug** tab shows the Core generation, reload state, previous DLL unload confirmation, and the local endpoint state. It also offers **Trainer log level** and **Copy pipe address** while the endpoint is listening.

`reload` requests a switch to the installed or already staged Core. `reload --package <zip>` accepts the Trainer Fluffy package and updates the Core, companion path picker, and `locales/*.json`. A pending package update must be applied before staging another one. Reload behavior and cleanup guarantees are defined in the [Trainer module spec](rustic-trainer-SPEC.md#core-reload).

The CLI reports success when the game PID stays the same, `reload.generation` increases, the state is `active`, and `reload.previous_unloaded` is true. It reports failure for `candidate_rejected`, `cleanup_timed_out`, `rolled_back`, or `start_failed`. If the outcome cannot be confirmed within the polling window, the CLI reports an unknown outcome. Check the Trainer UI or `re2_framework_log.txt` before retrying.

## Lua jobs and saved scripts

Each Lua request has fresh globals, access to the game `sdk`, and captured `print` output. Return JSON-compatible values and convert SDK objects to Lua tables before returning them. The Debug panel lists recent requests with source, output, errors, and controls to rerun a request or save its source. Search saved scripts by name or description, view source, edit details, run, or delete. The library remains visible while RPC is off, and run buttons require the Lua bridge to be ready.

`eval -` reads Lua from stdin. `eval` and `lua` accept optional `--name` and `--description` metadata. Exit status `0` means success, `1` means failure, and `2` means the submitted job needs follow-up via `result`. A client timeout can leave a job running. Closing the endpoint or resetting Lua cancels queued jobs and marks jobs of unknown outcome as `interrupted`. The latest 32 job records (source, state, return value, `stdout`, and error) are persisted under `status.jobs_dir`; `result <job-id>` falls back to disk across hot reloads, and `result --file '<jobs_dir>/<job-id>.json'` reads records offline after the game exits.

`saved get` reports `source_path`. A subsequent run reads the saved `.lua` file again. The library lives under `reframework/data/rustic-trainer/saved-lua/<id>/` with JSON metadata. `saved delete` moves the directory into `saved-lua/recovery`. Every execution retains its own source and metadata in the session history.

## Runtime snapshots, memory and performance

These commands use the same local Debug pipe. They are available independently of the Lua bridge.

- **Snapshot and preflight** report generation, sample age, phase, chapter, stage, player, partner, enemies and spawn state. Unavailable fields are `null`. The read-only preflight blocks on conditions such as `at_main_menu`, `game_paused`, unavailable menu state, a missing Lua bridge or a sample older than 1.5 seconds.
- **Memory probes** are read-only. Use `mem.aob_scan` with a hex pattern, optional `??` wildcards, `module` and `limit`. The default is the game executable. Replace `<module_base>` with the returned address before calling `mem.read`. `mem.read` accepts signed `offsets`, `size` and `format`, and validates the pages along a pointer chain.
- **Performance** samples while local JSON-RPC is enabled. `perf --reset` reports sample count, average and maximum since the last reset and p99 over the latest 128 samples per entry, then starts a new window. `game.*` and `render.*` track stages, including nested timings such as `game.sample` inside `game.update`. `hook.*` tracks 16 Rust pre/post callbacks and groups methods sharing a callback. Values are available in `*_us` and `*_ns`.

## Logs, crash reports and trace checkpoints

Structured log reads use a 512-entry buffer. `logs N --since <seq>` returns entries after the supplied sequence. A new core generation uses a new cursor.

`status.crash_report_path` gives the location of `crash-latest.json`. It can be read after the game exits. Reports include PID, reload generation, build, thread and recent Trainer logs. Rust panic reports include a backtrace. Windows exception reports also record the faulting module name/path/base, RVA, access violation operation and target address, x64 registers (`RIP/RSP/RBP/RAX/RCX/RDX/R8/R9`), and native stack frames (`module+RVA`). A Windows report marked `first_chance` may describe an exception the game handled; correlate it with the exit and the last logs.

`status.checkpoint_trace` confirms trace support in both the core and Lua bridge. Without tracing, `checkpoint()` writes no file. With tracing enabled, up to 64 labels of up to 256 UTF-8 bytes are saved per task. The Lua bridge appends checkpoints to the job's JSONL file as they occur. The CLI reports the `trace_path`, including when it loses the connection while waiting. `trace --file` reads the JSONL offline and tolerates a truncated last line. A trace without `finish` has an unknown outcome.

## UI inspection

While the game is rendering, `ui show` opens the Trainer even after a hot reload and `ui hide` closes it. Both commands return the current `visible` state after applying the request. Inspection works in focused and standby modes, including while the Lua bridge is waiting.

The full JSON tree includes each node's string `id`, `parent_id`, `role`, `label`, `value` and permitted `actions`. With a fresh token and a matching node, use `ui set <snapshot> <id> --text <value>` or `ui set <snapshot> <id> --number <value>` for controls that expose `set`. Text can be up to 4096 UTF-8 bytes. A successful action returns `{"state":"applied"}` after egui processes the input.

The JSON-RPC methods are `ui.show`, `ui.hide`, `ui.tree`, `ui.click` with `snapshot` and `id`, and `ui.set` with `snapshot`, `id` and a string or numeric `value`. Send each as a single request with an ID. The existing `status` response advertises `ui_inspection: true` for supporting builds. Only the latest snapshot can be used, and hiding the window or submitting a widget action invalidates it. Requests have a one-second deadline to reach and complete their UI frames. The tree and actions cover egui controls with AccessKit semantics. Charts, 3D gizmos and other custom drawing still require human pointer input.

| RPC code | Meaning and response                                                                                               |
| -------- | ------------------------------------------------------------------------------------------------------------------ |
| `-32020` | Trainer window hidden or unavailable. Use `ui show` and check that the game is rendering.                          |
| `-32021` | Snapshot or target changed. Read a new tree and locate the control again.                                          |
| `-32022` | The target does not expose the requested action or value type. Check its actions and value in the tree.            |
| `-32023` | A UI request or human input is active. Wait for the interaction to finish.                                         |
| `-32024` | The request timed out before submission. Read a new tree before issuing another action.                            |
| `-32025` | The action was submitted and its result is unknown. Read the current tree or inspect the game before trying again. |
| `-32004` | The response exceeds the pipe frame limit. Narrow the visible UI and read a new tree.                              |

## Screenshots

`screenshot` captures the game frame at its current render size. `screenshot --ui` includes the Trainer overlay. `--out <path.png>` specifies the output location. Lua can queue a capture with `screenshot(path?, include_ui?)` and read its status with `screenshot_result()` in a later request.

## Acceptance checks

- Verify required Debug access, request framing and currently advertised capabilities. Check Lua success, reported failure, follow-up state and saved job readback.
- Verify UI visibility, fresh snapshots, invalidation after an action or hide, unsupported actions and value types, deadline outcomes and frame limits. After an unknown outcome, inspect the current state before retrying.
- Verify log cursor changes across generations, offline crash and trace reads, truncation handling and screenshot inclusion of the overlay. See [recorded verification](runtime-verification-VERIFICATION.md#native-debugging-and-ui-inspection) and [remaining in-game coverage](rustic-trainer-ROADMAP.md#待扩展的实机验证).
