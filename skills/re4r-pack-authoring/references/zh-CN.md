# RE4R Pack 制作

[English](../SKILL.md)

适用于 Rustic Trainer 的原生 Schema 3 运行时资源包、完整人物套装、可复用部件、角色变体、跨包依赖、配置选项、预设及发布 ZIP 的制作、检查和打包。

## 阅读协议

- [Pack 协议 Schema 3](../../../docs/pack-protocol-v3-SPEC.md)和[清单 JSON Schema](../../../docs/pack-protocol-v3.schema.json)定义清单、资源和依赖。
- 人物包还须查阅 [Character Outfit v5](../../../docs/character-outfit-v5-SPEC.md)及其 [JSON Schema](../../../docs/character-outfit-v5.schema.json)。
- 从[制作流程](../../../docs/pack-authoring-WORKFLOW.md)获取构建命令，从 [CLI SPEC](../../../docs/pack-authoring-cli-SPEC.md)查询各命令行为。

## 选择模板

转换 Fluffy Mod 时，**按模块化拆分，而不是 1:1 机械复刻**：将独立的发型、头部、服装层和配饰拆分为 `outfit` + 可复用 `parts` + `options`，避免照搬 `modinfo.ini` 的整包互斥替换。若原 Mod 把素体、头发和服装合并在同一个 `.mesh` 里，打包前先在 **Blender** 中使用 [RE Mesh Editor (REME)](https://github.com/TrueShadow01/REME)（上游原版 [RE-Mesh-Editor](https://github.com/NSACloud/RE-Mesh-Editor)；物理链可配合 [RE-Chain-Editor](https://github.com/NSACloud/RE-Chain-Editor)）拆分成独立部件网格并重新导出；AI 自动化处理时可通过 [mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) 或 `blender --background --factory-startup --python <script.py>` 执行拆模与预览图渲染。

使用 `re4r-pack init <新目录> --id <稳定ID> --template <模板>` 创建 [官方模板](../../../examples/packs/)之一。

- `resource`：全局游戏资源替换。
- `outfit`：可独立装备的完整人物外观。
- `parts`：无需完整套装入口即可复用的部件。
- `patch`：修改现有外观，支持角色专属分支。
- `dependency`：组合另一个 Pack 提供的部件或体型。
- `options`：可选资源层和预设。

发布新版本时保持 Pack ID 稳定，并按 Schema 要求保证各作用域内的 ID 唯一。将占位文件和路径替换为真实资源及已核实的游戏资源路径。需要同时使用的变体应采用独立资源路径。可复用部件必须声明 `preview` 数组，没有图片时使用 `[]`。根据协议声明体型、依赖及成组替换。使用依赖模板时，提供 `example-parts` 或将引用改为真实的提供包及版本范围。

## 校验与发布

1. 运行 `re4r-pack validate <目录> --library <包库>`，确保依赖可用并修复全部报告问题。
2. 运行 `re4r-pack inspect <目录>` 核对装备入口、部件、配置组和预设。按需使用 `plan` 的 `--entry`、`--branch`、`--preset`、`--selection` 及可重复的 `--with` 检查相关变体与跨包组合的资源映射。
3. 运行 `re4r-pack build <目录> <新ZIP> --library <包库>`，然后校验输出 ZIP。输出必须位于源目录之外且尚不存在。
4. 在 Trainer 中实际验证资源以及所有支持的外观、配置和替换。根据适用范围检查渲染、兼容性、穿戴、移除和恢复，记录已验收与待验收的场景。
5. 在 Nexus 发布 ZIP，明确声明 Trainer 依赖、所需 Pack 及支持版本。仅分发有授权的资源。

模板中的文本占位文件用于离线结构检查。CLI 校验声明的资源、依赖和映射，实际渲染与游戏行为需要实机验收。
