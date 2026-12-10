# `std.character_outfit.v5` `DETAIL_SPEC`

人物 Pack 在 `extensions.official["std.character_outfit.v5"]` 公开部件和装备入口。包级结构、命名空间和条件依赖由 [Pack Schema 3](pack-protocol-v3-SPEC.md) 定义。字段结构见[人物换装 JSON Schema](character-outfit-v5.schema.json)。

## 部件、体型和成组使用

- `parts` 以部件 ID 为键。部件提供 `pfb`，可选 `label`、`key`、`initial_parts_off`、`layers` 和 `strands`。`key` 是原生无符号 32 位槽位键。`strands: true` 声明该部件需要 GPU 发丝。一套混搭使用该部件时，Trainer 启用相应发丝渲染。
- `part_sets` 以组 ID 为键，声明同包中至少两件必须一起使用的部件。普通应用前校验结果装扮中的组合是否完整。头、身体和肤色材质可由这种组合共同提供，材质仍从部件的层引用。独立发型、眼镜等可以单独搭配。修改相互依赖的部件按一次操作应用和撤销。
- 外观通过 `appearance.kind` 和可选的 `appearance.profile` 标识。`kind` 是该套装提供的外观角色 ID。`profile` 为 `包 ID:体型 ID`，原版体型使用 `vanilla:角色体型 ID`。本地包的体型标识和部件标识都应在更新时保持稳定。跨包匹配使用标识，即使原身体和衣裙来自不同的包。
- 身体部件可用 `provides_profile` 声明体型。衣服等部件可用 `compatible_profiles` 列出适配体型。装配结果中若有身体部件提供体型，使用该体型并校验它与入口声明一致。多个身体部件给出不同体型时报告冲突。未声明体型限制的部件可自由搭配。

每个部件必须提供 `parts.<id>.preview` 图片路径数组，无图时填 `[]`。目录包和 ZIP 中的路径均相对于该部件所属包的 `pack.json`。**Reusable parts** 中，有图的部件默认收起，点击部件名或箭头后按清单顺序加载图片。图片可在现有查看器中放大。展开预览与应用部件是独立操作。

## 装备入口

`entries` 中每项有稳定的 `id`、`label`、`targets` 和 `equip`。目标可为 `player`、`partner` 或二者。入口可提供独立的 `preview`、`dependencies`、`base_layers`、`groups`、`rules`、`presets` 和 `recommended`。作者可以在一个 Pack 同时发布 Ashley 校服和 Ada 晚礼服。校服的长裙、短裙和外套开关可配置成该入口的选项与预设。仅提供可复用部件的包可省略入口。

| `equip.mode`     | 行为                                                                                                                                  |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `compose`        | 使用 `base_parts`，再追加入口已选选项和命中规则提供的部件。声明顺序用于装配，同一部件只取第一次。整套默认外观可用 `appearance` 声明。 |
| `vanilla_preset` | 使用原版服装，可用 `preset_id` 指定原生预设。省略时继续使用玩家场景服装或队友装备前的预设。                                           |
| `patch`          | 根据当前穿戴目标和外观选择 `variants` 中的分支，对当前套装执行分支的 `edits`。                                                        |

入口选择使用[通用选择语义](pack-protocol-v3-SPEC.md#局部依赖与资源选择)。入口的选项和规则可以在 `extensions.official["std.character_outfit.v5"]` 中填写 `{"parts": [...]}`，引用该范围可用部件。包级选项和规则用于共享资源。入口及其选择按包 ID、入口 ID 和穿戴目标独立保存。玩家和队友选用同一张装备卡时可有不同配色、发型和自定义预设。

在 **Outfits** 中，未提供可复用部件的 Pack 直接显示适用于当前目标的装备或补丁入口。当唯一入口与 Pack 同名时，当前目标可用的装备操作和 **Reusable parts** 同在一张卡片上，标题只显示一次。多个装备入口可分别选择。

可展开的卡片标题带方向箭头，向右表示收起，向下表示展开。点击标题或箭头可切换部件、选项和预设的显示。预览使用独立开关，装备和补丁状态各有文字标识。

## 角色分流与强制试穿

补丁分支提供稳定的 `id`、`label` 和非空 `edits`；可提供 `dependencies`、`layers`、`match` 与 `compatible_profiles`。`match` 可按当前穿戴角色的 `character_kinds` 或当前装扮的 `appearance_kinds` 限定候选，字段都给出时须同时满足。原版装扮可以使用实际角色作为外观。当前装扮有显式外观声明时，按该声明匹配。

适用分支只有一个时直接应用。多个分支适用时让用户选择。Leon 穿 Ashley 外观时，可以显式选择 Ashley 分支。手选仍须满足分支声明的实际穿戴角色限制。给出 `compatible_profiles` 时，当前体型在名单内才可普通应用。缺少已知体型或体型不匹配时显示原因。

**强制试穿**可由用户单次确认，用于拆开成组部件，或绕过作者声明的体型匹配条件。界面列出本次要绕过的约束。实际目标、槽位、文件、依赖和资源冲突检查仍适用。保存可记录搭配需强制试穿，再次装备或导入时由当前操作者重新确认。

## 补丁与撤销

| `edits[].op` | 字段与行为                                                                  |
| ------------ | --------------------------------------------------------------------------- |
| `add`        | `part` 指定要加入的部件。部件须有可定位的原生键，当前装扮中该槽为空时添加。 |
| `hide`       | `slot` 指定要从当前装扮隐藏的原部件。                                       |
| `replace`    | `slot` 指定原部件，`part` 指定新部件及其资源。                              |

`slot` 必填 `key`，可附 `pfb` 约束原部件逻辑路径，路径按 ASCII 大小写不敏感比较。定位须唯一。普通发型与 GPU 发丝发型是同一槽的两个选择。选用其中一个时只加载该版本使用的部件和资源。GPU 发丝的实际显示需要在游戏图形设置中开启 **Hair Strands**。

一个分支中的全部操作作为一次应用。应用失败时保留之前的装扮与已确认资源。对同一槽先应用双马尾、再应用马尾时，撤销马尾回到双马尾，继续撤销回到底层发型。无关槽位的眼镜等改动保留。成组操作按同一次应用撤销。如果所选历史操作与较新的应用在槽位上重叠，先撤销较新的重叠操作。切换整套装扮或还原原装会清除该目标的补丁历史。

下面示例在同一个包发布一张整套装备卡和一张当前装扮补丁卡。预制体、槽位键和路径只用于示意。

```json
{
  "schema": 3,
  "id": "example-style",
  "name": "Example Style",
  "version": "1.0.0",
  "layers": { "models": { "mount": "assets/models" } },
  "extensionsUsed": ["std.character_outfit.v5"],
  "extensionsRequired": ["std.character_outfit.v5"],
  "extensions": {
    "official": {
      "std.character_outfit.v5": {
        "parts": {
          "body": {
            "pfb": "_example/body.pfb",
            "preview": [],
            "layers": ["models"]
          },
          "glasses": {
            "pfb": "_example/glasses.pfb",
            "preview": [],
            "key": 107,
            "layers": ["models"]
          }
        },
        "entries": [
          {
            "id": "school",
            "label": "Ashley School Outfit",
            "targets": ["player", "partner"],
            "appearance": { "kind": 110000, "profile": "vanilla:ashley" },
            "equip": { "mode": "compose", "base_parts": ["body"] }
          },
          {
            "id": "glasses",
            "label": "Add Glasses",
            "targets": ["player", "partner"],
            "equip": {
              "mode": "patch",
              "variants": [
                {
                  "id": "ashley",
                  "label": "Ashley",
                  "match": { "appearance_kinds": [110000] },
                  "edits": [{ "op": "add", "part": "glasses" }]
                }
              ]
            }
          }
        ]
      }
    }
  }
}
```

## 资源与冲突

先装配当前选择的部件，只有选中的部件和补丁分支提供资源。部件之间若给同一个虚拟路径提供不同来源，报告冲突。随后应用包基础层、包选项与规则、入口基础层、入口选项与规则，最后应用选中补丁分支声明的层。后一层可在同次使用中有意覆盖前一层。独立启用项以及不同穿戴角色共享游戏路径空间。

要让玩家和队友同款不同色，作者可以给两种配色的预制体及贴图分配独立游戏路径。若仍争用同一路径，报告具体路径和双方来源，并保留两人的当前装扮。还原一人时，另一人继续使用其已装备资源。

## 角色表现与搭配分享

- `recommended` 可提供 Trainer 支持的 `skeleton`、`motion_bank` 和 `action_voice`。默认只应用外观。用户可一并应用目标当前支持的表现选项，界面显示不可用原因。还原时恢复该次应用之前对应的设置。装备失败时一并恢复该次变更。
- `skeleton` 可选 `original`、`ada`、`ada_heels`、`ada_flat`、`ashley`、`ashley_flat`、`ashley_heels`。`motion_bank` 和 `action_voice` 可选 `original`、`ada`、`ashley`。队友支持随套装应用动作库，保留队友专用动作。队友恢复原装或热重载后，原版动作库的槽位数量、顺序和资源应恢复到换装前的状态。骨骼比例和动作语音以当前玩家的控件可用性为准。
- 保留本地保存预设和套装。本地套装引用装备入口时使用完整的 `包 ID#入口 ID`，装备或导出套装时报告无法解析的入口。导出文件使用独立的 JSON 格式，含 `format: "re4r-outfit"`、`version: 1`、`name`、`packs`、`base` 和 `patches`。可另填 `presentation` 和 `unsafe`，记录所选表现项和强制试穿需求。
- 导入时核对引用、包版本与已安装资源，列出缺包、版本差异、失效部件和入口。导入只创建本地待装备的搭配。显式装备时再次核对当前目标和资源。分享文件只保存搭配信息。

| 分享字段       | 内容                                                                                                |
| -------------- | --------------------------------------------------------------------------------------------------- |
| `packs`        | 来源包 ID 到保存时实际 SemVer 的映射。                                                              |
| `base`         | 保存一份入口引用、由 `parts` 指定的有序部件列表，或 `null`。`null` 表示在当前角色的原装上应用补丁。 |
| `patches`      | 按应用顺序保存入口引用及 `variant`，或部件和目标 `slot`。                                           |
| `presentation` | 所应用的 `skeleton`、`motion_bank`、`action_voice` 项目列表。                                       |
| `unsafe`       | 为 `true` 时，重新应用前提示当前操作者确认。                                                        |

入口引用用 `pack`、`entry` 和 `selections`，依次保存包 ID、入口 ID 和选项，选项值为单一 ID 或 ID 数组。部件引用用 `pack`、`part`。选择角色和补丁适用性以装备时的当前目标为准。

## 验收

- 同一个 Pack 的 Ashley 校服与 Ada 晚礼服分别装备，预设及选项互不影响。缺少一张卡的依赖时另一张卡可正常使用。
- Ashley 和 Ada 各用一个发型补丁分支。验证唯一分支、手动分支选择、歧义及 Leon 穿 Ashley 外观时的行为。
- 用 Ashley Reshape 的配套头身、Iberis 衣裙和独立发型验证正常应用、组应用失败恢复、强制试穿、配件独立撤销和 GPU 发丝的实际渲染。验证玩家与队友独立配色与同路径冲突诊断。
- 验证马尾 → 双马尾 → 原发型的撤销链，添加和隐藏可以单独撤销，成组改动整体撤销。验证表现设置和本地搭配导出、导入、缺包及失效引用。
- 用目录包和 ZIP 验证部件预览路径与图片顺序。展开有图部件才加载预览，无图部件直接显示名称，应用部件按钮与预览开关可独立使用。

<!-- spec-tasks -->
```json
{
  "tasks": [
    {
      "id": "rustic-trainer.pack-schema3-outfit-entries",
      "title": "实现并验证多个装备入口、独立选项和外观分支选择",
      "status": "pending_verification"
    },
    {
      "id": "rustic-trainer.pack-schema3-outfit-edits",
      "title": "实现并验证成组部件、体型匹配、单次强制试穿、补丁操作与逐步撤销",
      "status": "pending_verification"
    },
    {
      "id": "rustic-trainer.pack-schema3-outfit-rendering",
      "title": "验证 v5 混搭中的普通和 GPU 发丝发型、双角色独立配色和资源冲突",
      "status": "done",
      "verification": {
        "kind": "manual",
        "result": "passed",
        "verifiedBy": "haohaaaa",
        "note": "确认发丝人工复核第 1–4 步通过。Ashley 校服上的 GPU 马尾显示正常，可切换普通马尾，撤销后恢复 GPU 马尾，并可还原原装。双角色配色和同路径资源冲突见此前实机记录。",
        "verifiedAt": "2026-12-05",
        "report": "runtime-verification-VERIFICATION.md"
      }
    },
    {
      "id": "rustic-trainer.pack-schema3-outfit-sharing",
      "title": "实现并验证可选角色表现和搭配清单导入、导出与诊断",
      "status": "pending_verification"
    },
    {
      "id": "rustic-trainer.pack-schema3-outfit-action-voice",
      "title": "验证套装的可选动作语音及原声恢复",
      "status": "done",
      "verification": {
        "kind": "manual",
        "result": "passed",
        "verifiedBy": "haohaaaa",
        "note": "确认动作语音人工流程第 5 步全部通过。只换外观时挥刀声为 Leon，勾选 Action voice 后切换为 Ashley，还原原装后恢复 Leon 原声。",
        "verifiedAt": "2026-12-05",
        "report": "runtime-verification-VERIFICATION.md"
      }
    },
    {
      "id": "rustic-trainer.pack-schema3-partner-motion-restore",
      "title": "修复队友套装还原后残留的原版动作库重复槽位",
      "status": "done",
      "verification": {
        "kind": "automated",
        "result": "passed",
        "command": "pnpm --silent debug --json eval -",
        "verifiedAt": "2026-12-05",
        "report": "runtime-verification-VERIFICATION.md"
      }
    }
  ]
}
```
