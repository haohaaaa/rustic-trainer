# Pack 作者 CLI `TOPIC_SPEC`

`re4r-pack` 是独立的 Windows x64 离线 Pack 作者工具，使用 [Schema 3](pack-protocol-v3-SPEC.md) 和 [Character Outfit v5](character-outfit-v5-SPEC.md) 规则。校验和解析与 Trainer 使用同一协议行为。制作与发布入口见 [Pack 制作流程](pack-authoring-WORKFLOW.md)。

## 命令

| 命令                                                                                                                                           | 行为                                                                                                                 |
| ---------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `init <directory> --id <id> [--name <name>] [--template <template>]`                                                                           | 在新目录创建指定模板的清单；默认 `resource`。                                                                        |
| `validate <folder-or-zip> [--library <directory>]`                                                                                             | 定点校验包、文件、依赖和所有选择范围。缺少局部依赖时列出受影响范围。                                                 |
| `validate-library <directory>`                                                                                                                 | 扫描一级包库，报告重复 ID、解析错误、依赖和局部问题。                                                                |
| `inspect <folder-or-zip>`                                                                                                                      | 输出包 ID、版本、资源层、部件、装备入口与选择组。                                                                    |
| `build <directory> <output.zip> [--library <directory>]`                                                                                       | 通过校验后写出根目录含 `pack.json` 的 ZIP，再校验输出。                                                              |
| `plan <folder-or-zip> [--library <directory>] [--entry <id>] [--branch <id>] [--preset <id>] [--selection <json>] [--with <pack-id-or-entry>]` | 解析默认或指定的选择、入口与补丁分支，输出部件、资源层与虚拟路径；可重复指定同库的其他包或入口，以检查静态资源冲突。 |

`--selection` 为 JSON 对象，键为选择组 ID；单选值为选项 ID，多选值为选项 ID 数组。在预设之后生效。补丁需显式选择分支，除非只有一个。离线计划只涉及已声明的资源，不创建游戏对象或检查实际穿戴目标。模板名为 `resource`、`outfit`、`parts`、`patch`、`dependency`、`options`。

所有命令在成功时返回退出码 0，错误返回非零并输出具体原因。业务命令的结果及错误采用 JSON。校验发现不可用入口或选择时返回非零，便于发布检查发现缺失依赖。定点校验和规划以选定的包作为候选版本，使用同 ID 的候选版本取代库内版本参与检查。命令不连接游戏，不修改游戏文件或源包。创建和打包拒绝覆盖已有目标，输出 ZIP 不包含额外的外层目录。

## 模板验收

官方样例用自有或原版逻辑路径示意，不分发第三方游戏资产。示例资源使用普通文本占位文件供离线结构校验，必须替换为实际游戏资源并完成实机验收后才可发布。

<!-- spec-tasks -->
```json
{
  "tasks": [
    {
      "id": "rustic-trainer.pack-authoring-cli",
      "title": "验证独立 CLI、官方模板、目录与 ZIP、依赖和资源规划",
      "status": "done",
      "verification": {
        "kind": "automated",
        "result": "passed",
        "command": "cargo test --locked --no-default-features --features pack-cli --quiet",
        "verifiedAt": "2026-12-06"
      }
    }
  ]
}
```
