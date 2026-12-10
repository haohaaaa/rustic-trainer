# Rustic Trainer

Standalone Windows x64 REFramework plugin, DX12 egui overlay, outfit/resource Pack runtime, and CLI tooling for Resident Evil 4 Remake.

- [Development guide](docs/DEVELOPMENT.md) · [Workflow](docs/rustic-trainer-WORKFLOW.md) · [Module spec](docs/rustic-trainer-SPEC.md)
- [Documentation architecture](docs/meta/document-architecture.md)

## Quick Commands

- `pnpm dev` — incremental `dev` build of Core + sync `locales/*.json` + hot-reload (or offline install if game is closed)
- `pnpm package` — full Fluffy ZIP build (`dist/Rustic-Trainer.zip`)
- `pnpm release` — stripped, path-remapped public release ZIP (`dist/Rustic-Trainer-publish.zip`)
- `pnpm debug` — local JSON-RPC debug CLI (`status`, `reload`, `eval`, `ui`, `screenshot`, `logs`, `crash`)
- `pnpm test` — Rust unit tests + TypeScript tests
- `pnpm lint` — `cargo clippy` + `tsc --noEmit` + `pnpm docs:check`
