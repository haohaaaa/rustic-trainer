# RE4R Runtime Mod Pack Schema 3 `TOPIC_SPEC`

Schema 3 定义 Trainer 的运行时 Pack。基础协议统一描述所有 Pack 的资源、依赖和用户选择。[人物换装规格](character-outfit-v5-SPEC.md)定义人物装备行为。

## 版本与交付

- `pack.json` 是包根目录中的 UTF-8 清单。`schema` 固定为整数 `3`，`version` 是作者发布的包版本。依赖提供者和人物 Pack 的版本使用 SemVer。
- Trainer 和作者工具只接受 Schema 3。人物装备使用 `std.character_outfit.v5`。
- 一个 Pack 可交付为包库里的一级目录或 `.zip` 文件。ZIP 接受根目录清单或唯一一层外目录中的清单，使用未加密的 Stored 或 Deflate。路径统一使用 `/` 并相对 `pack.json` 所在目录。ZIP 最多包含 100,000 个条目，解包总大小最多为 32 GiB，清单最多为 4 MiB。越界路径、Windows 不可用的路径、链接及特殊文件、重名条目和无法解包的文件会导致校验失败。
- 重复 ID 的包均不可用。重扫后新的启用操作使用当前包库，已启用的资源继续使用已提交版本。可通过 **Packs → Library settings → Validate pack** 定点校验指定的 ZIP 或目录，依赖使用最近一次扫描完成的包库。

## 清单与命名空间

| 顶层字段                                                       | 含义                                             |
| -------------------------------------------------------------- | ------------------------------------------------ |
| `schema`、`id`、`name`                                         | 必填。包 ID 在包库内唯一且稳定。                 |
| `version`、`author`、`description`、`preview`                  | 包版本、作者、说明和包内预览图路径数组。         |
| `layers`、`base_layers`                                        | 资源层定义与每次使用包时挂载的基础层。           |
| `groups`、`rules`、`presets`                                   | 包级选择、条件叠加与选择预设。                   |
| `dependencies`                                                 | 安装并使用此包时各入口都必须满足的跨包版本条件。 |
| `extensionsUsed`、`extensionsRequired`、`extensions`、`extras` | 扩展声明、扩展载荷和可忽略的元数据。             |

普通 ID 使用 `[a-z0-9_-]+`。部件和资源层可用 `id` 引用当前包，或用 `pack_id:id` 引用当前作用域内的直接依赖。资源使用 `/` 分隔，映射目标相对 `natives/stm/` 且为小写。解析文件系统路径后仍须落在包根目录内。层内 `files` 覆盖 `mount` 的同路径映射。

`extensions` 和 `extras` 下使用 `official`、`vendor` 分区。官方扩展 ID 使用 `core.<name>.v<N>` 或 `std.<name>.v<N>`。第三方扩展使用发布者控制的反向域名，至少两段，例如 `com.example.material_variants.v1`。`extras` 键的版本后缀可省略，例如 `com.example.authoring`。字段格式详见下方 JSON Schema。

`extensionsUsed` 包含包级、入口及其所有选项和规则出现的扩展 ID。`extensionsRequired` 是其中的官方子集。未知可选扩展可忽略，缺少必需扩展时拒绝激活。`std.character_outfit.v5` 出现时须在两个数组中声明。已知对象的未知字段、非法键名和无效引用须报告位置。第三方扩展始终可以关闭而保留包的基础用途。

## 局部依赖与资源选择

- 包级 `dependencies`、`groups[].options[].dependencies` 和 `rules[].dependencies` 使用相同的 `包 ID → SemVer 条件数组`。人物装备入口与其补丁分支也可声明同形的依赖，作用范围见[人物换装规格](character-outfit-v5-SPEC.md#装备入口)。
- 版本条件使用完整的 `MAJOR.MINOR.PATCH`，支持精确匹配（`1.2.3`、`=1.2.3`）、`>`、`>=`、`<`、`<=`、`^`、`~`。同一字符串中以空格分隔的比较项必须同时成立，例如 `">=1.2.3 <2.0.0"`。每个数组至少一项，可用不同数组项表达多个候选范围。通配符、逗号和省略版本分量均无效。
- `^` 允许更新到最左侧非零版本分量的下一个值之前，例如 `^1.2.3` 接受 `1.2.3` 起的同主版本，`^0.3.0` 接受 `0.3.x`，`^0.0.3` 限定为 `0.0.3`。`~1.2.3` 接受从 `1.2.3` 起且主、次版本号相同的版本。构建元数据不影响匹配。候选预发布版本须有至少一项条件明确写出相同的三段版本号和预发布标识，例如 `">=1.2.3-rc.2 <1.3.0"` 可匹配 `1.2.3-rc.10`，跳过 `1.2.4-rc.1`。
- 包级依赖适用于整个包。局部依赖只在选中对应入口、分支、选项或命中对应规则时生效。同一个依赖 ID 在多个生效范围中出现时，安装版本须同时满足这些范围的条件。每个范围内的数组仍为任选其一。
- 同一作用域可引用自身和上层声明的直接依赖。选项、规则或分支的局部声明只授权本范围内的跨包引用。资源层和部件自身的外部引用使用定义它们的作用域。读取依赖包必要资源时仍检查其包级依赖和所引用的资源。
- 缺少局部依赖时，包的其他入口和选择仍可使用。界面在受影响的入口或选项显示缺包或版本原因。改动选项若使规则的依赖失效，保留当前状态并报告原因。默认选择不可用时，用户可改选可用项或补齐依赖。
- `single` 组选择恰好一项。`multi` 组可选零项。`when` 的条件均满足时应用规则。预设只改列出的组，`reset_to_defaults` 可先恢复默认值。应用顺序为基础层、已选选项层、命中规则层，阶段内采用声明顺序。人物入口的附加顺序见[资源与冲突](character-outfit-v5-SPEC.md#资源与冲突)。

这个纯资源包默认使用自带贴图。只有选择共享贴图时才需要安装提供该资源的包。

```json
{
  "schema": 3,
  "id": "example-reticle",
  "name": "Example Reticle",
  "layers": { "original": { "mount": "assets/default" } },
  "groups": [
    {
      "id": "style",
      "label": "Style",
      "mode": "single",
      "options": [
        { "id": "original", "label": "Default", "layers": ["original"] },
        {
          "id": "mint",
          "label": "Mint",
          "dependencies": { "example-reticle-colors": ["^1.0.0"] },
          "layers": ["example-reticle-colors:mint"]
        }
      ]
    }
  ]
}
```

## 校验、提交与验收

编辑器可用 [Schema 3 JSON Schema](pack-protocol-v3.schema.json) 和 [人物换装 JSON Schema](character-outfit-v5.schema.json) 校验结构。运行时定点校验另检查实际 ZIP、资源路径、部件和层引用、依赖版本及循环。局部依赖可报告到具体范围；其他范围仍可选择。校验保持当前包库、已装备套装和游戏文件原样。

激活前检查所选范围、候选映射和现有游戏文件。独立启用项对同一游戏路径引用同一来源时可以共享。需要不同来源时报告冲突路径和双方来源，保留当前状态。写入失败回滚文件。涉及换装时，游戏确认才提交新状态；拒绝或超时时尝试恢复上一套并报告结果。

异常退出后，Trainer 仅接管暂存记录能够证明由 Trainer 写入且未被修改的文件。无法确认归属的文件按现有游戏文件处理。

用纯资源包、单入口套装和独立发型补丁验证。目录、根目录 ZIP 和一层外目录 ZIP 应有相同的校验与计划结果。引用失效时指出具体项。

<!-- spec-tasks -->
```json
{
  "tasks": [
    {
      "id": "rustic-trainer.pack-schema3-validation",
      "title": "验证 Schema 3 结构、目录与 ZIP、分范围依赖、引用和不支持的协议版本诊断",
      "status": "done",
      "verification": {
        "kind": "automated",
        "result": "passed",
        "command": "cargo test --quiet -- --test-threads=1",
        "verifiedAt": "2026-12-05"
      }
    },
    {
      "id": "rustic-trainer.pack-schema3-library-smoke",
      "title": "在游戏内验证 Schema 3 包库扫描、定点校验、启停和重扫时保留已提交资源",
      "status": "done",
      "verification": {
        "kind": "automated",
        "result": "passed",
        "command": "cargo test --locked --quiet pack::",
        "verifiedAt": "2026-12-05",
        "report": "runtime-packs-VERIFICATION.md#运行时-mod-包"
      }
    }
  ]
}
```
