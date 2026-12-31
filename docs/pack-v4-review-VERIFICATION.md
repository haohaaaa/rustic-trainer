# Runtime Pack D1 独立评审与符合性案例

[评审入口与设计取舍](pack-v4-design-RESEARCH.md) · [P 条款](pack-protocol-v4-SPEC.md) · [O 条款](character-outfit-v6-SPEC.md) · [X 条款](outfit-exchange-v2-SPEC.md) · [变化与迁移](pack-v4-changes-WORKFLOW.md)

**证据界限。** 已进行 JSON Schema 元模式和结构样例校验。以下语义结果是草案的预期答案，供独立推演、提出反例和未来验收。没有执行游戏、作者工具或产品一致性验证。当前无人签署采纳。

## 1　结构复核

四份 Schema 采用 2020-12，命令在仓库根目录执行。已使用 Sourcemeta JSON Schema CLI 17.3.4。`-I` 表示逐条断言输入不符合结构。JSONL 每行是独立文档。不要把 JSONL 作为包交付。

```powershell
jsonschema metaschema docs/pack-types-v4.schema.json docs/pack-protocol-v4.schema.json docs/character-outfit-v6.schema.json docs/outfit-exchange-v2.schema.json
jsonschema validate docs/pack-protocol-v4.schema.json docs/pack-v4-cases/packs -r docs/pack-types-v4.schema.json -r docs/character-outfit-v6.schema.json
jsonschema validate docs/outfit-exchange-v2.schema.json docs/pack-v4-cases/shares -r docs/pack-types-v4.schema.json -r docs/character-outfit-v6.schema.json
jsonschema validate docs/pack-protocol-v4.schema.json docs/pack-v4-cases/invalid-packs.jsonl -I -r docs/pack-types-v4.schema.json -r docs/character-outfit-v6.schema.json
jsonschema validate docs/outfit-exchange-v2.schema.json docs/pack-v4-cases/invalid-shares.jsonl -I -r docs/pack-types-v4.schema.json -r docs/character-outfit-v6.schema.json
```

| 输入                                           | 结构判定                                                                                                                                     |
| ---------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| 四份 Schema                                    | 全部通过元模式                                                                                                                               |
| [五份清单](pack-v4-cases/packs/)               | 5 项均接受                                                                                                                                   |
| [两份分享](pack-v4-cases/shares/)              | 2 项均接受                                                                                                                                   |
| [清单反例](pack-v4-cases/invalid-packs.jsonl)  | 10 项均拒绝。依次为保留名、缺必需扩展、包级部件、模式串用、hide 带部件、不完整版本、多选条件空集合、未知字段、原装模式提供部件、目标路径大写 |
| [分享反例](pack-v4-cases/invalid-shares.jsonl) | 6 项均拒绝。依次为空搭配、扁平选择、补丁缺分支、基础含分支、版本范围、重复多选值                                                             |

这些 JSON 是协议输入，文件名用于区分样例。独立推演时各自视作包根 `pack.json`。假设声明的源文件存在，`mini-overlay` 的 `assets` 只有 `demo/reticle.tex`。假设所有逻辑 pfb 均可用，原生环境支持示例目标和表现，库中每个 ID 仅有示例版本，初始无其他映射或外部文件。没有附带游戏资产。

## 2　先独立推演，再对照结果

输入为 [summer.json](pack-v4-cases/shares/summer.json)，选择 player，实际 kind 为 100000，原始 motion_bank 为 original。按给定顺序逐条应用。下表中的路径都相对 `natives/stm/`。所有文件来源均相对各自包根。

| 阶段           | 可见槽位及部件                           | 结果                                                                                        |
| -------------- | ---------------------------------------- | ------------------------------------------------------------------------------------------- |
| 基础           | 10 body、108 hair、20 skirt              | 外观 110000，体型 `atelier-body:small`。裙装同时来自选项与规则，只取一次。接受动作库 ashley |
| 第一次 style   | 10 body、108 short、20 skirt、30 glasses | 替换继承 108。原始 hair 专属贴图退出，眼镜追加                                              |
| 第二次 style   | 10 body、108 long、20 skirt、30 glasses  | `demo/SHORT.pfb` 匹配短发，部件自身的 107 不改变 108。长发要求 strands，保留眼镜            |
| 尝试先撤第一次 | 与上行完全相同                           | 两次操作都触及 108，拒绝该次撤销                                                            |
| 撤第二次       | 与第一次完全相同                         | 短发恢复，长发的 strands 要求消失，眼镜保留                                                 |
| 再撤第一次     | 与基础完全相同                           | 眼镜移除，基础发型恢复，动作库仍为 ashley                                                   |
| 整体恢复       | 恢复原装                                 | 示例映射全部解除，动作库 original                                                           |

**最终映射共七条。** 基础五条固定映射加一条头发，第一次操作后增加眼镜。列出的来源就是冲突检查使用的逻辑身份。

| 虚拟路径           | 第二次操作后的来源                                                                        |
| ------------------ | ----------------------------------------------------------------------------------------- |
| `demo/body.pfb.17` | `atelier-body:body.bin`                                                                   |
| `demo/skin.tex`    | `atelier-skin:skin.bin`                                                                   |
| `demo/trim.tex`    | `atelier-school:black.bin`                                                                |
| `demo/skirt.tex`   | `atelier-school:white.bin`                                                                |
| `demo/badge.tex`   | `atelier-school:star.bin`                                                                 |
| `demo/hair.tex`    | `studio-style:long.bin`，前两步依次是 `atelier-school:base.bin`、`studio-style:short.bin` |
| `demo/glasses.tex` | `studio-style:glasses.bin`                                                                |

来源集合恰为 `atelier-school@2.0.0`、`atelier-body@1.1.0`、`atelier-skin@1.2.0`、`studio-style@1.0.0`。校服入口 → 身体库 → 皮肤库。造型包独立使用，体型字符串不增加边。没有 HUD 和准星。两次造型不得合并。若将目标改为 partner，且宿主提供相同操作条件，应保持这张表，表现只请求队友支持的动作库。

第二份输入 [parts.json](pack-v4-cases/shares/parts.json) 只有 10 body，应得到上述前两条映射，来源仅身体库和皮肤库。单独启用身体库的 overlay 只得到 `demo/hud.tex`，仍须检查依赖版本。独立启用 [mini-overlay](pack-v4-cases/packs/mini-overlay.json) 只得到 `demo/reticle.tex`。

## 3　单变量反例与预期

除明确说明外每行都从原始样例重新开始。清单变化视为候选发布的独立实验，不把更改后的清单当作原分享来源。语义拒绝不要求结构校验器发现。

| 编号 | 最小变化                                                              | 预期与条款                                                             |
| ---- | --------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| C01  | 校服入口直接引用 `atelier-body:mesh`                                  | 已声明依赖，但层私有。入口不可用，身体库自身可取用该层。P3、P8         |
| C02  | 校服入口直接引用 `atelier-skin:skin`，仍只依赖身体库                  | 越级引用，清单无效。若另声明入口对皮肤库的直接依赖则通过授权。P5       |
| C03  | 删除身体库自己的 `mesh` 定义，仍在部件中引用                          | 失效本地引用，整包无效。P8                                             |
| C04  | 校服入口颜色第一项增加不存在的局部依赖                                | 默认不可用，不自动改成 plain。手选 plain 后可用。P5、P6                |
| C05  | 校服包另声明身体库 `<1.1.0`，入口范围不变                             | 同时满足才可用，已装 1.1.0 不符合包级要求。P5                          |
| C06  | 校服某可选项依赖 Z，Z 包级依赖校服，双方版本均满足                    | 仅选中该项并形成闭环时阻断。未选且无其他引入该边的使用时不阻断。P5     |
| C07  | 入口 detail 选择 star 和 pin，交换数组顺序                            | 两次均不产生 badge，规则不命中，skirt 保留。P6                         |
| C08  | 包级 color 选 plain，入口应用 plain 预设并设置 reset_to_defaults 为真 | 包级仍为 plain，入口 color 为 plain，detail 为空。P6                   |
| C09  | 同一包导出 a，声明配套 [a,b]、[b,c]，未导出 b 和 c                    | 部分公开配套组无效。全部导出后仅穿 a 需明确确认。O1、O4                |
| C10  | 将 short 专属层移到 first 分支的共享层，其他不变                      | first 的眼镜仍有效，第二次产生异源同路径冲突，保留短发和眼镜。O5       |
| C11  | 删除第一条补丁后直接选择 second                                       | 108 上仍为基础发型，pfb 不符，不能靠强制试穿跳过。O4                   |
| C12  | first 的第二步改为添加已有键 10 的部件                                | 第一条操作整体失败，短发也不出现。O4                                   |
| C13  | 让第二个可见身体提供另一种合法体型                                    | 多重提供值硬拒绝。若只将衣裙兼容表改成另一已声明体型则允许逐次确认。O4 |
| C14  | 让第二个角色穿同款同源基础，再只给玩家换短发                          | 玩家短发与队友基础头发争用同一虚拟路径，拒绝并保留两人原状态。P7、O5   |
| C15  | 让两名角色穿同款同源基础，再还原任意一人                              | 另一人保留全部六条基础映射。P7                                         |
| C16  | 删除分享里的 atelier-skin 记录，库仍提供原版来源                      | 完整来源集合不符，拒绝原样应用。X2、X3                                 |
| C17  | 仅将安装的皮肤库版本改为 `1.2.0+repack`                               | 依赖仍满足，分享报告版本差异，仅可确认后另存迁移。P5、X3               |
| C18  | 从分享中删去 detail 的值，即使该组缺省为空                            | 两表结构仍合法，按原版本复核时缺组，禁止默认填补。X2                   |
| C19  | 搭配写 `unsafe:true`，当前无例外                                      | 导入不应用，应用时仍提示历史标记。写 false 也不能绕过实际例外。X3      |
| C20  | 从分享中删去动作库请求，保留作者推荐                                  | 不改变动作库。X2、O6                                                   |
| C21  | 目录和 ZIP 包内同一文件仅路径大小写不同                               | 树中重名拒绝。不同容器中各自只有一份同拼写的合法树则计划等价。P4       |
| C22  | 安装另一份同 ID 更高版本的身体库                                      | 同 ID 两份均不可用，禁止自动择新。P3                                   |
| C23  | 同一分支先 replace 到 108，再按刚换上的 pfb 执行 hide                 | 第二步可见前一步，结果隐藏，整次撤销恢复原发。O4–O6                    |
| C24  | 未知可选 vendor 载荷仅提供制作标注                                    | 忽略后基础计划不变。改成未知必需官方扩展并包括合法载荷则整包不可用。P8 |

## 4　审计回报格式

建议每项发现记录条款号、输入引用或最小改动、预期结果、另一个可能结果、影响的使用者、兼容风险和建议补充的反例。优先指出会让同一输入产生不同依赖、不同文件、不同槽位或丢失历史的歧义。区分规范矛盾、结构未约束但正文有定义、领域资料缺失和设计政策分歧。未能从文档推出的结果标为未定义。
