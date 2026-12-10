# Pack 制作 `WORKFLOW`

作者可以用 Windows x64 的 `re4r-pack.exe` 离线制作、校验和打包。协议约定见 [Pack Schema 3](pack-protocol-v3-SPEC.md)、[Character Outfit v5](character-outfit-v5-SPEC.md)和 [CLI SPEC](pack-authoring-cli-SPEC.md)。

## 准备工具

Fluffy ZIP 内的 `reframework/data/rustic-trainer/pack-authoring/` 随 Trainer 安装，也可以整目录解压到工作位置。先在 PowerShell 中进入该目录，接着选一个可写的目录存放自己的 Pack。

```powershell
$packCli = (Resolve-Path .\re4r-pack.exe).Path
$packExamples = (Resolve-Path .\examples\packs).Path
& $packCli --help
```

从源码构建时，在仓库根目录运行下方命令。该构建不需要 REFramework 绑定生成环境，也不需要运行游戏。

```powershell
cargo build --locked --no-default-features --features pack-cli --bin re4r-pack --release
$packCli = (Resolve-Path target/release/re4r-pack.exe).Path
$packExamples = (Resolve-Path examples/packs).Path
& $packCli --help
```

## 选择模板并制作

转换现有 Fluffy Mod 或新建 Pack 时，遵循 **模块化与可复用优先** 原则：不要机械照搬 Fluffy 的整包互斥选项结构，而应按 **主套装（`outfit`）+ 可复用部件（`parts`，如独立发型/头部/配件）+ 图层选项（`options`）+ 全局资源（`resource`）** 拆分设计，让玩家能在游戏内跨包混搭。

- **仅清单/文件重组**：若原 Mod 各部位或资源本就独立，可直接映射到 `pack.json`；
- **模型拆分与预览渲染（Blender）**：若原 Fluffy Mod 将头发、头部、素体与服装合并在同一个 `.mesh` 中，需先使用 **Blender** 配合 [RE Mesh Editor (REME)](https://github.com/TrueShadow01/REME)（上游原版 [RE-Mesh-Editor](https://github.com/NSACloud/RE-Mesh-Editor)；若涉及物理链可配合 [RE-Chain-Editor](https://github.com/NSACloud/RE-Chain-Editor)）将网格与材质按部位拆分导出为独立 `.mesh`，再纳入 `parts` 或 `options`。使用 AI 助手自动化转包时，可通过 [mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) 或 `blender --background --factory-startup --python <script.py>` 执行批处理拆模与离屏渲染预览图。

[官方示例](../examples/packs/)包含 `resource`、`outfit`、`parts`、`patch`、`dependency` 和 `options` 六种模板。它们使用文本文件演示资源引用和组合关系，可作为结构检查样本。实际发布时须替换所有占位资源与示例游戏路径。

```powershell
& $packCli validate-library $packExamples
& $packCli init my-pack --id my-pack --name 'My Pack' --template options
```

编辑 `my-pack/pack.json` 和资产目录。保持 ID 稳定，核对资源路径、入口、体型兼容、预设及外部依赖。可复用部件的 `preview` 必须存在，没有图片时填写 `[]`。依赖模板引用 `example-parts`，制作时需替换为自己的提供包或在库内提供该示例。

## 校验、规划与打包

```powershell
& $packCli validate my-pack
& $packCli inspect my-pack
& $packCli plan my-pack --preset alternate
& $packCli plan my-pack --selection '{"color":"default"}'
& $packCli build my-pack my-pack.zip
& $packCli validate my-pack.zip
```

上述命令针对 `options` 模板。存在跨包依赖时给 `validate`、`plan` 和 `build` 添加 `--library <包库目录>`。包库直接包含 Pack 文件夹或 ZIP。`plan` 可通过 `--entry` 选择装备入口，`--branch` 选择补丁分支，并重复使用 `--with` 加入其他 Pack 或完整入口 ID 检查并用资源冲突。

校验失败时根据 JSON 错误定位清单、资源路径、依赖或选择范围，修正后重跑。打包输出必须是源目录外尚不存在的 ZIP。

## 实机验收与发布

使用 Trainer 的 Pack 库加载发布 ZIP，在实际目标角色或游戏场景中验证资源、穿戴、选项切换、移除、恢复及并用效果。记录覆盖范围，并在 Nexus 发布时声明 Trainer 和其他必需 Pack 的版本要求。只有获得分发授权的资源才能随 ZIP 发布。

Agent 可使用 [English Skill](../skills/re4r-pack-authoring/SKILL.md) 或[中文 Skill](../skills/re4r-pack-authoring/references/zh-CN.md)完成制作流程。
