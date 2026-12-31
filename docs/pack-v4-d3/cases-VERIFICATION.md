# D3 互操作验收与推演答案

**第二阶段材料。** 先按[审计任务](audit-WORKFLOW.md)独立推演，再对照本页。[协议](pack-protocol-v4-SPEC.md)优先。下列语义均为人工预期，结构校验不代表已运行游戏、资产检查、迁移器或语义求值器。

## 输入和结构检查

每个 cases/packs 文件都是独立 pack.json 的内容。cases/updates 是互斥替换版本，禁止和旧版一起加载。cases/shares 是完整输入，expected 是预期输出。路径和编号均为虚构。上下文见[场景](scenarios-REFERENCE.md)。

在仓库根目录用 PowerShell 和 JSON Schema CLI 17.3.4 复核。进入目录后五个 Schema 保持同级。`-I` 要求每个反例均失败。

```powershell
Set-Location docs/pack-v4-d3
jsonschema metaschema pack-types-v4.schema.json pack-core-v4.schema.json pack-protocol-v4.schema.json character-outfit-v6.schema.json outfit-exchange-v2.schema.json
$refs = @('-r','pack-types-v4.schema.json','-r','character-outfit-v6.schema.json','-r','pack-core-v4.schema.json')
jsonschema validate pack-core-v4.schema.json cases/future.json cases/packs -r pack-types-v4.schema.json
jsonschema validate pack-protocol-v4.schema.json cases/packs cases/updates @refs
jsonschema validate outfit-exchange-v2.schema.json cases/shares expected @refs
jsonschema validate pack-protocol-v4.schema.json cases/invalid-packs.jsonl -I @refs
jsonschema validate outfit-exchange-v2.schema.json cases/invalid-shares.jsonl -I @refs
```

- 核心 10 份常规输入及 1 份未知必需扩展。人物组合 10 份及 1 份升级。分享 7 份和 1 份预期。
- [包反例](cases/invalid-packs.jsonl) 第 1–6 行检查用途、旧结构、保留命名空间。7–10 检查成员互斥、空 pfb 主名、旧维度与递归透出。11–15 检查旧多槽替换、缺模型限制、重绘方式互斥和 add。16–18 检查必需声明、旧集合和共享组混写。
- [分享反例](cases/invalid-shares.jsonl) 第 1–2 行检查空请求。3–7 检查越界编辑、未限定引用、逻辑名和 bind。8–10 检查旧部件引用、伪造授权和旧双表。每行只主张结构拒绝，可能同时有语义错误。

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

## 验收边界

还应对照同键双实例、不同键同模型、混合批次、双目标与 overlay 争用、缺少原生上下文和不完整历史。报告应逐条区分结构错误、本地语义无效、组合不可用、需确认及无法判定。人工答案若与规范不一致，记录冲突，不能以本页替代规范。
