# RC2 互操作验收与复核

规则以 [P](pack-protocol-v4-SPEC.md)、[O](character-outfit-v6-SPEC.md)、[X](outfit-exchange-v2-SPEC.md) 为准。每个清单代表一个独立包根。同 ID 一次只安装一个版本。资源、编号与外观均为虚构，假设资源存在且目标上下文满足未另行说明的前提。行为结果为人工预期。

## 输入与结构检查

- [S1–S17 场景](scenarios-REFERENCE.md)使用 `cases/assembly/`，导出对照在 `cases/expected/`，S17 模板在 `migration/`。S18–S19 使用 `cases/packs/` 和 `cases/updates/`，两组同名 studio 不可混用。S20–S21 使用 `atelier/`。S18 和 S20 的分享在 `cases/shares/`。
- S1–S17 含 11 份基础清单、3 份升级、1 份未知必需扩展和 6 份模板，另有 8 个扩展容器正例及 4 个反例。分享包含 16 份输入和 5 份预期输出。全套复核命令和统计见文末。
- [包反例](cases/assembly/invalid-packs.jsonl) 第 1–6 行检查用途、旧结构、保留命名空间。7–10 检查成员互斥、空 pfb 主名、旧维度与递归透出。11–15 检查旧多槽替换、缺模型限制、重绘方式互斥和 add。16–18 检查必需声明、旧集合和共享组混写。19–20 检查表现 ID 和透出默认值类型。
- [分享反例](cases/assembly/invalid-shares.jsonl) 第 1–2 行检查空请求。3–7 检查越界编辑、未限定引用、逻辑名和 bind。8–10 检查旧部件引用、伪造授权和旧双表。第 11 行显式空 with。每行只主张结构拒绝，可能同时有语义错误。

## S1　交错试穿

[原始会话](cases/assembly/shares/session.json) 以 1 为首批。基础顺序为 10 身体、11 头、20 短白裙、108 原发。上身、下身及腿为 atlas:curvy，脚为 vanilla:ashley，外观 110000，动作库 ashley。基础来源 atlas 和 school。没有 HUD，无需 atlas-fx。

| 批  | 变化                                                       | 仍在使用的历史意义                           |
| --- | ---------------------------------------------------------- | -------------------------------------------- |
| 1   | salon 短发替换到 108，hair.tex 变 short.bin                | 定义键 107 不移走原槽                        |
| 2   | 新来源 hatpack 加入 40，新增 hat.tex                       | 3 的眼镜不是帽子的一部分                     |
| 3   | 追加 salon 眼镜 30                                         | 删除 2 和 4 后仍保留 30                      |
| 4   | 撤下 40 和 hat.tex                                         | 单删 2 无法命中，单删 4 恢复帽子             |
| 5   | 108 变长发并要求发丝，hair.tex 变 long.bin                 | 1 已无编辑贡献。显式请求 1 仍在会话里        |
| 6   | ink 的 red.bin、red_normal.bin、red_short.bin 替代对应通道 | 不产生 hem_long.tex。lining.bin 不变         |
| 7   | pastel 的 blue.bin 赢得 fabric                             | normal 和 hem_short 都恢复 school 的普通来源 |

最终可见顺序 10、11、20、108、30。`demo/` 下 skin.tex 取 atlas 的 skin.bin，hair.tex 取 salon 的 long.bin，skirt.tex 取 pastel 的 blue.bin，normal.tex、hem_short.tex、lining.tex 分别取 school 的 base_normal.bin、hem_short.bin、lining.bin。动作库仍 ashley。无例外。会话有六包。X4 单删 1、6，再成组删 2 和 4。保留 3、5、7，来源 atlas、school、salon、pastel，见[精简文件](cases/expected/summer.json)。本地撤 7 恢复红，精简文件导入后撤最后一批恢复白。

## S2–S8　组合判定

| 编号 | 输入或单变量变动                                                                             | 应当观察到的结果                                                                                                                                                |
| ---- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| S2a  | long 定位追加 short.pfb                                                                      | 1 仍为必要前提，单撤失败。仅按键时可单撤。两种情况下 salon 都要保留                                                                                             |
| S2b  | 3 重复应用，再比较编辑原记录                                                                 | 追加时 30 已占用，拒绝且保留历史。原位编辑重放仍只有一副眼镜                                                                                                    |
| S2c  | 基础先 hide 108 再 add 同键后 replace                                                        | 撤 add 后没有目标，同时去掉 hide 和 add 会重新指向原槽，身份不同，均不能静默通过                                                                                |
| S2d  | 给 1 加推荐并显式选语音                                                                      | 到 5 时失效。若把加镜移入 1 并删除 3，则 1 因眼镜仍生效，语音保留，不得拆删                                                                                     |
| S3a  | 改为长裙，调整基础色，逐批撤蓝及红                                                           | 蓝时普通长裙边和法线，撤蓝恢复红长裙边，撤红显示新基础色                                                                                                        |
| S3b  | 另一目标以相同资源穿白裙                                                                     | 若最终玩家裙色不同，P7 拒绝，两个目标保持原样。对外不逐次提交中间色                                                                                             |
| S3c  | [本地修复](cases/assembly/shares/local.json)                                                 | 单独列出 school 2.0.0 的 lining.bin 到 repair 1.0.0 的 repair.bin 和 demo/lining.tex。拒绝不生效。unsafe 不能批准。升级 school 后即使重写版本表仍不满足精确依赖 |
| S4a  | [周末](cases/assembly/shares/weekend.json) 缺 school                                         | 仅需 wardrobe 和 atlas，color 不出现。选裙子后缺包才阻断。显式保留非活动 color 拒绝                                                                             |
| S4b  | school 升级，weekend 选裙子                                                                  | 白配鞋仍合法。红不配鞋合法，红配 match 拒绝，不能把鞋悄悄改白                                                                                                   |
| S4c  | hats 选金发及帽，取消帽                                                                      | 头发从 tucked.pfb 恢复 pony.pfb，均取 gold.bin。眼镜可独立选。tail 补丁使用同一染色定义                                                                         |
| S5a  | [袜靴](cases/assembly/shares/legs.json)                                                      | 10 关闭索引 4，腿变 socks:thick，脚不变。整批撤销恢复。只撤袜子使靴子缺 required，硬拒绝                                                                        |
| S5b  | 在 atlas 基础直接加 socks:pin，不加 boot                                                     | 可确认缺件并标 unsafe。去掉 covers 同时保留两种腿型则硬拒绝。索引越界不能确认                                                                                   |
| S6a  | 用 2.1.0 替换 school 后导入 S1                                                               | 兼容模式提示 gloss=off 并重验，严格拒绝。把记录版本也写成 2.1.0 但仍缺 gloss，拒绝                                                                              |
| S6b  | 仅升级 atlas，删掉保存的 school.color                                                        | 即使有 white 默认也拒绝。仅补丁号变化的声明包缺组选迁移。降级、跨 0.y、预发布不同不自动重放                                                                     |
| S7a  | [直接基础](cases/assembly/shares/direct.json) 和 [原装](cases/assembly/shares/original.json) | 前者为黑长裙与身体。后者仅隐藏原生 20，无包。原生 20 不唯一时失败                                                                                               |
| S7b  | 开启 display                                                                                 | atlas overlay 未启用时拒绝。显式开启后 HUD 取 display 的 dark.bin，high 另加 lines.tex。不能只关 atlas                                                          |
| S8   | [未来扩展](cases/assembly/future.json)                                                       | 核心结构通过，不支持 std.future.v1 时整包不可用。去掉必需声明且无其他用途则结构拒绝                                                                             |

## S9–S13　表现、导出与升级

**S9　推荐表现。** [studio](cases/assembly/packs/studio.json) 和 [请求](cases/assembly/shares/studio.json) 只提供语法证据。三个键均能通过结构校验。无资料时标待验证，不能提交依赖未知能力的请求。仅动作库支持时只选动作库成功，三项全选整体失败，不能部分应用。假设全部支持时三项均可用。未请求时仍可穿戴，原始入口的 targets 单独排除了 partner。若仅扩展 targets，队友仍只接受动作库。leom 可读但不在设定的能力表内，不作模糊纠错。

**S10　裁剪候选。** 下表以请求从 1 起编号。每例中单删均不成功。两件物品先后进入或退出，过程中出现的其他键与槽身份无关。

| 输入                | 第一遍与第二遍                                                                                                             | 规范导出                                                                                  |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| pair-add            | `{1,2}` 和 `{1,3}` 各漏一条 hide 的前提，合并为 `{1,2,3}`                                                                  | [pair](cases/expected/pair.json)，只留 atlas                                              |
| pair-hide           | `{1,3}` 和 `{2,3}` 各露出另一件，合并为 `{1,2,3}`                                                                          | 同一份 pair                                                                               |
| reused-key          | 四个不同槽，集合为 `{1,2}`、`{2,3}`、`{3,4}`、`{4,5}`。单删中间批次虽可能仍命中 40，却改变后续操作命中身份。传递合并为 1–5 | 同一份 pair                                                                               |
| keep-index          | 先加袜靴，分别脱靴及袜。集合为 `{1,3}`、`{1,2}`。整删后身体 10 上的 4 号索引重新开启                                       | 保留 [原三批](cases/assembly/shares/keep-index.json) 和 socks。无可见袜靴不代表已还原身体 |
| pair-add 改原装基础 | 全删会成为 null 基础加空 patches                                                                                           | X1 不允许空操作，保留三批和两包，不生成空文件                                             |

**S11　从无参数到可染色。** 仅把 hatpack 换为 1.1.0，严格拒绝。兼容模式提示版本变化，补 dye=black，经接受后得到 [hat](cases/expected/hat.json)。省略 with 的对象以及直接 add、replace 同理，仍须满足目标槽前提。显式空 with 在结构阶段拒绝。若把来源记录也改为 1.1.0，缺少已有参数直接拒绝。只升补丁、无显式单选默认均转迁移。

**S12　局部默认与条件。** 仅升级 wardrobe 后，受影响的是该入口的活动组。len 的局部默认 long 保留原来锁定的长裙，extras 取空集。原 color 和 shoes 不变，见 [evening](cases/expected/evening.json)。裤子只补 extras，不读 school。预设可静态包含 color，但若显式改选裤子，预设对非活动组的写入仍导致拒绝。只升级 school 不会给未升级的 wardrobe 增加选择，也不应用 school#summer 的 gloss。去掉 len.default 后引用源无显式默认，旧分享须迁移，新建交互按首项 short。局部默认引用不存在的值时拒绝，不能回退到来源或首项。

**S13　结构与能力边界。** [16 行探针](cases/assembly/regressions.jsonl) 在人物组合 Schema 下均被拒绝。核心 Schema只拒绝 8、9、14、15，其他行仍需领域检查。

| 行号  | 区别                                                                   |
| ----- | ---------------------------------------------------------------------- |
| 1–7   | 人物载荷误放在入口、入口选项和规则、部件选项和规则、overlay 选项和规则 |
| 8–9   | 空 overlay 组或规则                                                    |
| 10–13 | 空入口层、空分支层、单元素 members、空 with                            |
| 14–16 | 旧 shared_groups 与 use、没有资源用途的纯选项、空选项层                |

对同一请求，`=2.0.0` 的普通范围接纳 2.0.0+repack。X3 严格模式和 O6.2 的本地例外均不接纳该变化。不得通过勾选 unsafe 绕过。

## S14–S17　扩展、条件选择与迁移

**S14　容器和条目。** envelopes 的八行在核心与组合结构层都可读。第 1–4 行在相同上下文的效果相同，均只映射准星。第 5 行多了一个普通选择，保留该组后可去掉选项的空容器。第 6 行在 extras 内有命名条目，不能用空容器等价规则删除，亦不取得人物能力。第 7 行确实声明了未来能力，未知必需能力阻断。第 8 行声明必需却无对应挂载，按 P8 拒绝，不能用空 official 冒充载荷。invalid-envelopes 中前两行是 null，核心拒绝。第 3 行错误挂载，第 4 行具名人物载荷无用途，通用核心结构可读，组合拒绝。成员没有 extensions 挂载点，即使为空也拒绝。

**S15　重新进入。** 初始为黑短裙、配鞋。仅改裤子违反 match 约束，失败后仍有 color=black、len=short、shoes=match 和 school 依赖。改裤子同时撤鞋成功，只保留 bottom=pants、shoes=none、extras=[]，来源 wardrobe、atlas。再选裙子取入口长度 long、来源颜色 white，不恢复旧选择。见 [完整再导出](cases/expected/reentry.json)。从裤子改用 evening 则为黑长裙配鞋，本次再写 short 则为黑短裙。移除局部默认的新建交互按来源首项 short，旧分享的补值仍受 X3 限制。缺 school 时重新进入失败，裤子和原来源不变。

**S16　实际走到第二遍的例子。** 批次 1 在 40 创建帽子，批次 2 在 30 创建眼镜，只有帽子带 demo/hat.tex。批次 3 将 40 换成眼镜，30 换成帽子，稳定槽均不变，帽子贴图跟随新实例。批次 4 撤下 40，批次 5 撤下 30 及贴图。单删 1 或 2 令批次 3 失去目标，单删 3 令后续模型不符，单删 4 或 5 令配件可见。第一遍 `{1,3,4}` 和 `{2,3,5}` 均使剩余 hide 的模型不符。第二遍只通过批次 3 连接，整组删除，得到 [pair](cases/expected/pair.json)。

- 两个 pfb 条件都去掉时，先单删 3，再分开清理两件，最终仍为 pair。
- 只去掉最后一条的限制，先删 `{1,3,4}`，再删 `{2,5}`。只去掉前一条的限制，顺序相反。无需进入第二遍。
- 原始批次 3 若另加 pin，则缺 boot 须确认。其余操作不移除 pin，删除整组改变可见部件，保留五批、socks 以及 unsafe。若拒绝确认，不提交该候选。

**S17　旧版模板。** 见[迁移核对表](changes-WORKFLOW.md)。六份分别通过组合结构校验。dependency 的外观能匹配补丁的 ashley 分支，但其基础没有键 107，编辑必须失败。只有使用具有对应可定位槽的另一基础时才能进一步检查模型、效果和冲突。不能从 appearance.kind 自动创建发型槽。

## S18　单个效果跟随发色

同时启用一个人物请求中的 [studio 1.0](cases/packs/studio.json) 公开发型和 [glaze](cases/packs/glaze.json) 重绘。只更换提供者至 [1.1](cases/updates/studio-1.1.0.json)、[1.2](cases/updates/studio-1.2.0.json)。`dye` 每次扩充两条路径。正例只测试单个发型部件的逻辑装配，不假设它能单独还原游戏人物。

| studio | 可选颜色   | 丝光 / 霜色展开路径数 | 每个可用颜色实际替换数 |
| ------ | ---------- | --------------------- | ---------------------- |
| 1.0.0  | 金         | 2 / 1                 | 2 / 1                  |
| 1.1.0  | 金、红     | 4 / 2                 | 2 / 1                  |
| 1.2.0  | 金、红、蓝 | 6 / 3                 | 2 / 1                  |

- [金发丝光](cases/shares/gold.json)在 1.0 严格模式可用。升级 studio 后严格模式拒绝。兼容模式确认差异再重验，无缺值。即使所有增量均未命中，仍只写金发两条。撤销恢复普通映射。
- [蓝发连续重绘](cases/shares/blue.json)在 1.0、1.1 因降级拒绝。1.2 依次得到丝光双通道、霜色底色与 studio 原法线。撤销霜色恢复丝光双通道。先撤销丝光则允许当前显示不变。按 X4 在本例固定上下文试删，早期丝光可删，霜色须保留。只导入精简后的结果不能再撤出已删丝光。
- 将蓝发分享改为旧金发，首个重绘只保留基础层，后续霜色仍保留增量。再把发色改回蓝色，首个重绘前缀交集为空，应拒绝。后续有效霜色不能掩盖错误。
- 同快照两目标同色同丝光，路径同源可合并。只改一方或一方丝光、一方霜色时冲突，保留双方原状态。改成金、蓝分色后所列纹理互不冲突，仍须复查其他资源。

## S19　授权、版本和层

| 在独立副本上做单项改动                                            | 预期                                                              |
| ----------------------------------------------------------------- | ----------------------------------------------------------------- |
| 在 1.1 上把蓝色段提前至 `1.1.1`，使用具有 1.1 端口的 `1.1.1` 快照 | 即使穿金发也因端口越界拒绝。在 1.2 上单测会漏报                   |
| 蓝色段引用不存在的本包层或缺少源文件，当前只安装 1.0              | 本地声明或交付无效。外部快照缺失时不能把未来端口记为已验证        |
| 激活层拼错蓝色底色路径，另一个通道正确                            | 全含检查失败。不得静默滤除错误路径                                |
| 目标为 `1.2.0+fix1`                                               | 取全部段，严格重放仍须匹配完整版本。不得改变本地例外授权          |
| 即使 P5 另行接纳预发布、零主版本或 2.x                            | 使用 1.x 增量的请求拒绝，不能退回基础段。不受影响的用途按 P8 处理 |
| 仅另一个兄弟选项声明 studio 依赖                                  | 缺直接授权，增量不产生依赖。不得借旁观包或分支授权                |
| 两段使用不同层名却展开到相同路径，文件相同                        | 即使未激活也无效。段内按序覆盖规则不变                            |

[结构反例](cases/invalid-packs.jsonl)每行一份独立清单。第 1–4 行缺基础层、空增量、缺下界、空段层表。5–8 行为短版本、预发布、构建后缀与零主版本。9–11 行为附加条件、本地例外与全局覆盖。12、13 行在 `compose` 或 `add` 上强行写键。[分享反例](cases/invalid-shares.jsonl)依次在直选实例写键、在入口请求写增量和直接嵌入重绘。

[语义探针](cases/semantic.jsonl)十行都应通过结构检查。这里独立假设同名 studio 1.1 的 `hair` 公开 `dye` 覆盖 `a.tex`、`b.tex`、`c.tex`，键 9108 唯一，至少持有 `a.tex`，且导出 `ink` 层。不要与 S18 的文件混用。首行为正对照。第 2–5 行分别使用主版本起点、相同下界、逆序、不同主版本。第 6–10 行分别为跨段重键、外包增量层、同包目标、本地层缺失、外包基础层。均应在语义审查拒绝。

## S20　跨请求条件的边界

使用 [Atelier 套装](atelier/packs/atelier-outfit-1.0.0.json)和[发型库](atelier/packs/atelier-hair-1.0.0.json)。

1. 同一 Valerie 入口选择外部长发并勾选耳机。入口约束命中，拒绝。
2. [先戴耳机](cases/shares/headset-first.json)再用换发补丁。基础的 `hair_style` 不活动。补丁选择长发不会回写基础值。撤销换发恢复内置发型与耳机。
3. [先换长发](cases/shares/hair-first.json)再直选耳机。耳机是公开件，满足头部适配且键空闲时可加入。撤销耳机保留长发。后两条均无持续互斥，未验证实际网格穿插。

## S21　槽位身份的边界

取 Celina 外观和同一发型库。直接 `compose` 装入 `atelier-hair:hair`，唯一发型键仍为 9108，按 9107 定位的编辑找不到目标。切换到有内置 9107 头发的 `celina_casual`，按 9107 做单成员 `replace`，保留该槽身份和键，当前部件为 `atelier-hair:hair`。若有两个相同键且无进一步定位信息，须拒绝歧义，不能用 `expect` 消歧。若同一基础修改后原稳定槽无法追踪，未改的后续补丁不得自动改绑。

## 验收边界与检查记录

- 冻结时，Gemini Neon High 独立复核了三份 SPEC、五份 Schema、S18 的四份清单和两份分享，未发现冻结阻塞项。S20 分享和 JSONL 探针由维护者另验。
- 五份 Schema 元校验通过。O6 示例与 glaze 丝光编辑的 JSON 值一致。按声明路径核对三版共 12 个发色与效果组合，均符合 S18 表格。
- 使用本目录文件共执行 197 次输入结构检查。43 份清单分别通过容器和人物组合检查，34 份分享通过。53 个包反例和 14 个分享反例均按预期拒绝。10 个语义探针均通过结构检查，仍须按 S19 分别判定语义。
- 另在内存副本中把 13 个包结构反例分别还原为有效对照，均通过。以上只覆盖结构、声明对照与局部数据，未运行完整语义求值、独立双实现、真实游戏、资产交付、玩家授权与恢复测试。验收预期不计入实机证据。

### 复核命令

仓库根目录，PowerShell，JSON Schema CLI 17.3.4。`-I` 表示所有输入都应被拒绝。

```powershell
Set-Location docs/pack-v4-rc2
jsonschema metaschema pack-types-v4.schema.json pack-core-v4.schema.json pack-protocol-v4.schema.json character-outfit-v6.schema.json outfit-exchange-v2.schema.json
$refs = @('-r','pack-types-v4.schema.json','-r','character-outfit-v6.schema.json','-r','pack-core-v4.schema.json')
$packs = @('cases/assembly/packs','cases/assembly/updates','cases/assembly/future.json','cases/assembly/envelopes.jsonl','migration','atelier/packs','weekend/packs','cases/packs','cases/updates')
jsonschema validate pack-core-v4.schema.json @packs -r pack-types-v4.schema.json
jsonschema validate pack-protocol-v4.schema.json @packs @refs
jsonschema validate outfit-exchange-v2.schema.json cases/assembly/shares cases/expected atelier/shares weekend/shares cases/shares @refs
jsonschema validate pack-protocol-v4.schema.json cases/assembly/invalid-packs.jsonl cases/assembly/regressions.jsonl cases/assembly/invalid-envelopes.jsonl cases/invalid-packs.jsonl -I @refs
jsonschema validate outfit-exchange-v2.schema.json cases/assembly/invalid-shares.jsonl cases/invalid-shares.jsonl -I @refs
jsonschema validate pack-protocol-v4.schema.json cases/semantic.jsonl @refs
```
