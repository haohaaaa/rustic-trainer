# D4 互操作验收与推演答案

**第二阶段材料。** 先按[审计任务](audit-WORKFLOW.md)独立推演，再对照本页。[协议](pack-protocol-v4-SPEC.md)优先。下列语义均为人工预期，结构校验不代表已运行游戏、资产检查、迁移器或语义求值器。

## 输入和结构检查

每个 cases/packs 文件都是独立 pack.json 的内容。cases/updates 是互斥替换版本，禁止和旧版一起加载。cases/shares 是完整输入，expected 是预期输出。路径和编号均为虚构。上下文见[场景](scenarios-REFERENCE.md)。

在仓库根目录用 PowerShell 和 JSON Schema CLI 17.3.4 复核。进入目录后五个 Schema 保持同级。`-I` 要求每个反例均失败。

```powershell
Set-Location docs/pack-v4-d4
jsonschema metaschema pack-types-v4.schema.json pack-core-v4.schema.json pack-protocol-v4.schema.json character-outfit-v6.schema.json outfit-exchange-v2.schema.json
$refs = @('-r','pack-types-v4.schema.json','-r','character-outfit-v6.schema.json','-r','pack-core-v4.schema.json')
jsonschema validate pack-core-v4.schema.json cases/future.json cases/packs -r pack-types-v4.schema.json
jsonschema validate pack-protocol-v4.schema.json cases/packs cases/updates @refs
jsonschema validate outfit-exchange-v2.schema.json cases/shares expected @refs
jsonschema validate pack-protocol-v4.schema.json cases/invalid-packs.jsonl -I @refs
jsonschema validate outfit-exchange-v2.schema.json cases/invalid-shares.jsonl -I @refs
jsonschema validate pack-protocol-v4.schema.json cases/regressions.jsonl -I @refs
```

- 核心 11 份常规输入及 1 份未知必需扩展。人物组合 11 份及 3 份升级。分享 14 份和 4 份预期。
- [包反例](cases/invalid-packs.jsonl) 第 1–6 行检查用途、旧结构、保留命名空间。7–10 检查成员互斥、空 pfb 主名、旧维度与递归透出。11–15 检查旧多槽替换、缺模型限制、重绘方式互斥和 add。16–18 检查必需声明、旧集合和共享组混写。19–20 检查表现 ID 和透出默认值类型。
- [分享反例](cases/invalid-shares.jsonl) 第 1–2 行检查空请求。3–7 检查越界编辑、未限定引用、逻辑名和 bind。8–10 检查旧部件引用、伪造授权和旧双表。第 11 行显式空 with。每行只主张结构拒绝，可能同时有语义错误。

## S1　交错试穿

[原始会话](cases/shares/session.json) 以 1 为首批。基础顺序为 10 身体、11 头、20 短白裙、108 原发。上身、下身及腿为 atlas:curvy，脚为 vanilla:ashley，外观 110000，动作库 ashley。基础来源 atlas 和 school。没有 HUD，无需 atlas-fx。

| 批  | 变化                                                       | 仍在使用的历史意义                           |
| --- | ---------------------------------------------------------- | -------------------------------------------- |
| 1   | salon 短发替换到 108，hair.tex 变 short.bin                | 定义键 107 不移走原槽                        |
| 2   | 新来源 hatpack 加入 40，新增 hat.tex                       | 3 的眼镜不是帽子的一部分                     |
| 3   | 追加 salon 眼镜 30                                         | 删除 2 和 4 后仍保留 30                      |
| 4   | 撤下 40 和 hat.tex                                         | 单删 2 无法命中，单删 4 恢复帽子             |
| 5   | 108 变长发并要求发丝，hair.tex 变 long.bin                 | 1 已无编辑贡献。显式请求 1 仍在会话里        |
| 6   | ink 的 red.bin、red_normal.bin、red_short.bin 替代对应通道 | 不产生 hem_long.tex。lining.bin 不变         |
| 7   | pastel 的 blue.bin 赢得 fabric                             | normal 和 hem_short 都恢复 school 的普通来源 |

最终可见顺序 10、11、20、108、30。`demo/` 下 skin.tex 取 atlas 的 skin.bin，hair.tex 取 salon 的 long.bin，skirt.tex 取 pastel 的 blue.bin，normal.tex、hem_short.tex、lining.tex 分别取 school 的 base_normal.bin、hem_short.bin、lining.bin。动作库仍 ashley。无例外。会话有六包。X4 单删 1、6，再成组删 2 和 4。保留 3、5、7，来源 atlas、school、salon、pastel，见[精简文件](expected/summer.json)。本地撤 7 恢复红，精简文件导入后撤最后一批恢复白。

## S2–S8　组合判定

| 编号 | 输入或单变量变动                                                           | 应当观察到的结果                                                                                                                                                |
| ---- | -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S2a  | long 定位追加 short.pfb                                                    | 1 仍为必要前提，单撤失败。仅按键时可单撤。两种情况下 salon 都要保留                                                                                             |
| S2b  | 3 重复应用，再比较编辑原记录                                               | 追加时 30 已占用，拒绝且保留历史。原位编辑重放仍只有一副眼镜                                                                                                    |
| S2c  | 基础先 hide 108 再 add 同键后 replace                                      | 撤 add 后没有目标，同时去掉 hide 和 add 会重新指向原槽，身份不同，均不能静默通过                                                                                |
| S2d  | 给 1 加推荐并显式选语音                                                    | 到 5 时失效。若把加镜移入 1 并删除 3，则 1 因眼镜仍生效，语音保留，不得拆删                                                                                     |
| S3a  | 改为长裙，调整基础色，逐批撤蓝及红                                         | 蓝时普通长裙边和法线，撤蓝恢复红长裙边，撤红显示新基础色                                                                                                        |
| S3b  | 另一目标以相同资源穿白裙                                                   | 若最终玩家裙色不同，P7 拒绝，两个目标保持原样。对外不逐次提交中间色                                                                                             |
| S3c  | [本地修复](cases/shares/local.json)                                        | 单独列出 school 2.0.0 的 lining.bin 到 repair 1.0.0 的 repair.bin 和 demo/lining.tex。拒绝不生效。unsafe 不能批准。升级 school 后即使重写版本表仍不满足精确依赖 |
| S4a  | [周末](cases/shares/weekend.json) 缺 school                                | 仅需 wardrobe 和 atlas，color 不出现。选裙子后缺包才阻断。显式保留非活动 color 拒绝                                                                             |
| S4b  | school 升级，weekend 选裙子                                                | 白配鞋仍合法。红不配鞋合法，红配 match 拒绝，不能把鞋悄悄改白                                                                                                   |
| S4c  | hats 选金发及帽，取消帽                                                    | 头发从 tucked.pfb 恢复 pony.pfb，均取 gold.bin。眼镜可独立选。tail 补丁使用同一染色定义                                                                         |
| S5a  | [袜靴](cases/shares/legs.json)                                             | 10 关闭索引 4，腿变 socks:thick，脚不变。整批撤销恢复。只撤袜子使靴子缺 required，硬拒绝                                                                        |
| S5b  | 在 atlas 基础直接加 socks:pin，不加 boot                                   | 可确认缺件并标 unsafe。去掉 covers 同时保留两种腿型则硬拒绝。索引越界不能确认                                                                                   |
| S6a  | 用 2.1.0 替换 school 后导入 S1                                             | 兼容模式提示 gloss=off 并重验，严格拒绝。把记录版本也写成 2.1.0 但仍缺 gloss，拒绝                                                                              |
| S6b  | 仅升级 atlas，删掉保存的 school.color                                      | 即使有 white 默认也拒绝。仅补丁号变化的声明包缺组选迁移。降级、跨 0.y、预发布不同不自动重放                                                                     |
| S7a  | [直接基础](cases/shares/direct.json) 和 [原装](cases/shares/original.json) | 前者为黑长裙与身体。后者仅隐藏原生 20，无包。原生 20 不唯一时失败                                                                                               |
| S7b  | 开启 display                                                               | atlas overlay 未启用时拒绝。显式开启后 HUD 取 display 的 dark.bin，high 另加 lines.tex。不能只关 atlas                                                          |
| S8   | [未来扩展](cases/future.json)                                              | 核心结构通过，不支持 std.future.v1 时整包不可用。去掉必需声明且无其他用途则结构拒绝                                                                             |

## S9–S13　D4 增量

**S9　推荐表现。** [studio](cases/packs/studio.json) 和 [请求](cases/shares/studio.json) 只提供语法证据。三个键均能通过结构校验。无资料时标待验证，不能提交依赖未知能力的请求。仅动作库支持时只选动作库成功，三项全选整体失败，不能部分应用。假设全部支持时三项均可用。未请求时仍可穿戴，原始入口的 targets 单独排除了 partner。若仅扩展 targets，队友仍只接受动作库。leom 可读但不在设定的能力表内，不作模糊纠错。

**S10　裁剪候选。** 下表以请求从 1 起编号。每例中单删均不成功。两件物品先后进入或退出，过程中出现的其他键与槽身份无关。

| 输入                | 第一遍与第二遍                                                                                                             | 规范导出                                                                         |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| pair-add            | `{1,2}` 和 `{1,3}` 各漏一条 hide 的前提，合并为 `{1,2,3}`                                                                  | [pair](expected/pair.json)，只留 atlas                                           |
| pair-hide           | `{1,3}` 和 `{2,3}` 各露出另一件，合并为 `{1,2,3}`                                                                          | 同一份 pair                                                                      |
| reused-key          | 四个不同槽，集合为 `{1,2}`、`{2,3}`、`{3,4}`、`{4,5}`。单删中间批次虽可能仍命中 40，却改变后续操作命中身份。传递合并为 1–5 | 同一份 pair                                                                      |
| keep-index          | 先加袜靴，分别脱靴及袜。集合为 `{1,3}`、`{1,2}`。整删后身体 10 上的 4 号索引重新开启                                       | 保留 [原三批](cases/shares/keep-index.json) 和 socks。无可见袜靴不代表已还原身体 |
| pair-add 改原装基础 | 全删会成为 null 基础加空 patches                                                                                           | X1 不允许空操作，保留三批和两包，不生成空文件                                    |

**S11　从无参数到可染色。** 仅把 hatpack 换为 1.1.0，严格拒绝。兼容模式提示版本变化，补 dye=black，经接受后得到 [hat](expected/hat.json)。省略 with 的对象以及直接 add、replace 同理，仍须满足目标槽前提。显式空 with 在结构阶段拒绝。若把来源记录也改为 1.1.0，缺少已有参数直接拒绝。只升补丁、无显式单选默认均转迁移。

**S12　局部默认与条件。** 仅升级 wardrobe 后，受影响的是该入口的活动组。len 的局部默认 long 保留原来锁定的长裙，extras 取空集。原 color 和 shoes 不变，见 [evening](expected/evening.json)。裤子只补 extras，不读 school。预设可静态包含 color，但若显式改选裤子，预设对非活动组的写入仍导致拒绝。只升级 school 不会给未升级的 wardrobe 增加选择，也不应用 school#summer 的 gloss。去掉 len.default 后引用源无显式默认，旧分享须迁移，新建交互按首项 short。局部默认引用不存在的值时拒绝，不能回退到来源或首项。

**S13　结构与能力边界。** [16 行探针](cases/regressions.jsonl) 在 D3 人物组合 Schema 全通过，在 D4 人物组合全拒绝。D4 核心只拒绝 8、9、14、15，其他行仍需领域检查。

| 行号  | 区别                                                                   |
| ----- | ---------------------------------------------------------------------- |
| 1–7   | 人物载荷误放在入口、入口选项和规则、部件选项和规则、overlay 选项和规则 |
| 8–9   | 空 overlay 组或规则                                                    |
| 10–13 | 空入口层、空分支层、单元素 members、空 with                            |
| 14–16 | 旧 shared_groups 与 use、没有资源用途的纯选项、空选项层                |

对同一请求，`=2.0.0` 的普通范围接纳 2.0.0+repack。X3 严格模式和 O6.2 的本地例外均不接纳该变化。不得通过勾选 unsafe 绕过。D3 复测时从上面的 PowerShell 目录切换到 `../pack-v4-d3`，用该目录的组合 Schema 及同名引用执行 `jsonschema validate pack-protocol-v4.schema.json ../pack-v4-d4/cases/regressions.jsonl @refs`，不加 `-I`。

## 验收边界

还应对照同键双实例、不同键同模型、混合批次、双目标与 overlay 争用、缺少原生上下文和不完整历史。报告应逐条区分结构错误、本地语义无效、组合不可用、需确认及无法判定。人工答案若与规范不一致，记录冲突，不能以本页替代规范。
