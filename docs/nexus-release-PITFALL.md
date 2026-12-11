# Nexus Mods 发布 `PITFALL`

## Nexus Mods 不允许上传含 `.exe` 的 Rustic Trainer ZIP

完整发布 ZIP 内有 `re4r-pack-picker.exe` 和 `re4r-pack.exe`，直接上传 Nexus Mods 会触发 `.exe` 文件限制。给 Nexus Mods 上传时，用 `pnpm release:nexus` 生成的 `dist/Rustic-Trainer-nexus.zip`，或取 GitHub Release 中同版本的 `-nexus.zip`，上传前确认归档内没有 `.exe` 条目。

- **v1.0.1** 新增 Nexus 专用打包，省去两个 `.exe`，保留 Loader 和 Core 的 DLL，以及 Pack 制作文档、模板和 Schema。[v1.0.1 发布](https://github.com/haohaaaa/rustic-trainer/releases/tag/v1.0.1)
- **v1.0.2** 补上缺少 `re4r-pack.exe` 时的 AI 制作提示，引导用户用随包 Schema 检查清单结构，或从 GitHub 获取含 CLI 的完整包。两个版本的 Nexus ZIP 均于 2026-12-11 核对过归档内容。[v1.0.2 发布](https://github.com/haohaaaa/rustic-trainer/releases/tag/v1.0.2)
