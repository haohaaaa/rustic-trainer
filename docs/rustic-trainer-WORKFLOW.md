# Rustic Trainer `WORKFLOW`

Use this workflow when changing or investigating runtime behavior. Start with the relevant section of the [`MODULE_SPEC`](rustic-trainer-SPEC.md). For the live session, first confirm the game is running in the intended scene and the local Debug endpoint is enabled. See [debug `TOOLING`](re4r-debug-TOOLING.md) and [source and SDK `REFERENCE`](re4r-debug-REFERENCE.md).

## Development loop

1. **Establish a baseline.** Match the running build and record the game PID and core generation. Have the player enter the intended level, then confirm chapter, stage, gameplay readiness and bridge readiness. Identify the live objects and record the state you will check or restore.
2. **Prove the smallest reversible change.** Check the source and the matching TDB signatures, then verify assumptions with a read-only Lua probe. If source and SDK references leave a native behavior unresolved, inspect the matching artifact with REA (via `rizin` and `rz-ghidra`) and verify the finding in the live game. Keep game SDK writes in the task-specific probe. Test one change at a time. Sample the effect after the game has advanced and confirm that restoration works on the same live objects. Use the snapshot, Lua readback, logs or screenshots as evidence.
3. **Investigate failures before retrying.** A request can return successfully and still fail on a later game frame. For a timeout, recheck the job outcome and live state. For an exit, correlate the persisted trace and crash report with the recorded PID and generation. For a failing SDK lookup, compare the running build from `status`, the first failure in the [REFramework log](re4r-debug-REFERENCE.md#logs-and-settings), and the TDB signature. Use the matching executable and SDK dump to resolve the faulting frame when the logs leave the cause unclear. [Logs and crash reports](re4r-debug-TOOLING.md#logs-crash-reports-and-trace-checkpoints) · [REA](re4r-debug-TOOLING.md#rea)
4. **Implement, check and hot-reload.** Move the verified behavior into Rust, including the restore path. Run checks and hot-reload with `pnpm dev`. Verify the reload advanced the generation in the same PID and unloaded the previous core. Reacquire the UI tree, log cursors and live objects before testing. [Core reload](DEVELOPMENT.md#build-package-and-hot-reload)
5. **Verify through the normal feature entry point.** Drive Trainer controls through built-in UI inspection, then read back the gameplay result. Use the player's input for checks that need actual play, such as walking, interacting or confirming that an AI actor follows. Confirm the reverse operation and, for features that remain active, test cleanup by reloading while the feature is active. Record which scene and behaviors were verified and which remain open. A registered game context or loaded mesh establishes one spawn step. Check placement, rendering, behavior and cleanup separately, and attribute the result with a single active Trainer.
6. **Leave a reproducible handoff.** Keep reusable probes in `lua/reference/`. Record observed results in the [verification notes](runtime-verification-VERIFICATION.md) and future work in the [`ROADMAP`](rustic-trainer-ROADMAP.md). Deliver the single Fluffy ZIP when installation is needed.

```powershell
pnpm lint
pnpm test
pnpm package
```

## Resume in a new conversation

Start from the recorded PID, Core generation, chapter and stage. Use the recorded probe or command, observed outcome, final or restored state, and next unchecked condition to choose the next step. When the process, scene or generation has changed, acquire a fresh baseline and obtain new UI snapshots and live object references before resuming.

When reusing native analysis, confirm that the executable or DLL matches the recorded build and hash. RVAs and field offsets apply to the artifact and type layout that were inspected.
