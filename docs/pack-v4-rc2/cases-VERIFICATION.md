# RC2 冻结验收与独立审计

规则以 [P](pack-protocol-v4-SPEC.md)、[O](character-outfit-v6-SPEC.md)、[X](outfit-exchange-v2-SPEC.md) 为准。[S1–S17](../pack-v4-rc1/scenarios-REFERENCE.md) 沿用原始输入与[行为预期](../pack-v4-rc1/cases-VERIFICATION.md)，改用本目录的规范和 Schema。以下用例补充本轮差异。每个清单代表一个独立包根。同 ID 只安装一个版本。实体、路径、键和外观是虚构输入，假设资源存在且目标上下文满足未另行说明的前提。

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

使用 [Atelier 套装](../pack-v4-rc1/atelier/packs/atelier-outfit-1.0.0.json)和[发型库](../pack-v4-rc1/atelier/packs/atelier-hair-1.0.0.json)。

1. 同一 Valerie 入口选择外部长发并勾选耳机。入口约束命中，拒绝。
2. [先戴耳机](cases/shares/headset-first.json)再用换发补丁。基础的 `hair_style` 不活动。补丁选择长发不会回写基础值。撤销换发恢复内置发型与耳机。
3. [先换长发](cases/shares/hair-first.json)再直选耳机。耳机是公开件，满足头部适配且键空闲时可加入。撤销耳机保留长发。后两条均无持续互斥，未验证实际网格穿插。

## S21　槽位身份的边界

取 Celina 外观和同一发型库。直接 `compose` 装入 `atelier-hair:hair`，唯一发型键仍为 9108，按 9107 定位的编辑找不到目标。切换到有内置 9107 头发的 `celina_casual`，按 9107 做单成员 `replace`，保留该槽身份和键，当前部件为 `atelier-hair:hair`。若有两个相同键且无进一步定位信息，须拒绝歧义，不能用 `expect` 消歧。若同一基础修改后原稳定槽无法追踪，未改的后续补丁不得自动改绑。

## 冻结检查记录

- Gemini Neon High 分别进行了能力裁决和独立一致性审计。后一次取得三份 SPEC、五份 Schema、S18 的四份清单与两份分享。未报冻结阻塞项。它对金发和蓝发的纸面推演与上述预期一致。后补的 S20 分享与 JSONL 探针由主持方另验。
- 五份 Schema 元校验通过。与 RC1 对照，除标题外的结构变化仅为 `override.properties.port_additions` 和 `dependentRequired`。O6 示例与 glaze 丝光编辑的 JSON 值一致。按声明路径核对三版共 12 个发色与效果组合，均符合 S18 表格。
- 旧输入共 137 次结构检查。容器 12、人物组合 43、分享 31 次接受，组合 40、分享 11 次按预期拒绝。新输入 38 次，含容器 4、人物组合 4、分享 4、结构反例 16 和语义探针 10。另用 RC1 人物组合 Schema 对 glaze 作一次反向检查，预期拒绝。合计 176 次输入检查，含相同输入在不同 Schema 下的检查。
- 另在内存副本中把 13 个包结构反例分别还原为有效对照，均通过。以上只覆盖结构、声明对照与局部数据，未运行完整语义求值、独立双实现、真实游戏、资产交付、玩家授权与恢复测试。验收预期不计入实机证据。

### 复核命令

仓库根目录，PowerShell，JSON Schema CLI 17.3.4。`-I` 表示所有输入都应被拒绝。

```powershell
Set-Location docs/pack-v4-rc2
jsonschema metaschema pack-types-v4.schema.json pack-core-v4.schema.json pack-protocol-v4.schema.json character-outfit-v6.schema.json outfit-exchange-v2.schema.json
$refs = @('-r','pack-types-v4.schema.json','-r','character-outfit-v6.schema.json','-r','pack-core-v4.schema.json')
$old = '../pack-v4-rc1'
jsonschema validate pack-core-v4.schema.json cases/packs cases/updates -r pack-types-v4.schema.json
jsonschema validate pack-protocol-v4.schema.json cases/packs cases/updates @refs
jsonschema validate outfit-exchange-v2.schema.json cases/shares @refs
jsonschema validate pack-core-v4.schema.json "$old/cases/future.json" "$old/cases/packs" -r pack-types-v4.schema.json
$rehearsal = @("$old/rehearsal/coast-skirt-1.0.0.json", "$old/rehearsal/coast-skirt-1.1.0.json", "$old/rehearsal/coast-skirt-2.0.0.json", "$old/rehearsal/weekend-set-1.0.0.json")
jsonschema validate pack-protocol-v4.schema.json "$old/cases/packs" "$old/cases/updates" "$old/cases/future.json" "$old/cases/envelopes.jsonl" "$old/migration" "$old/atelier/packs" "$old/atelier-first/packs" "$old/first-trial/packs" @rehearsal @refs
jsonschema validate outfit-exchange-v2.schema.json "$old/cases/shares" "$old/expected" "$old/atelier/shares" "$old/atelier-first/shares" "$old/first-trial/shares" "$old/rehearsal/black-share.json" @refs
jsonschema validate pack-protocol-v4.schema.json "$old/cases/invalid-packs.jsonl" "$old/cases/regressions.jsonl" "$old/cases/invalid-envelopes.jsonl" -I @refs
jsonschema validate outfit-exchange-v2.schema.json "$old/cases/invalid-shares.jsonl" -I @refs
jsonschema validate pack-protocol-v4.schema.json cases/invalid-packs.jsonl -I @refs
jsonschema validate outfit-exchange-v2.schema.json cases/invalid-shares.jsonl -I @refs
jsonschema validate pack-protocol-v4.schema.json cases/semantic.jsonl @refs
jsonschema validate "$old/pack-protocol-v4.schema.json" cases/packs/glaze.json -I -r "$old/pack-types-v4.schema.json" -r "$old/character-outfit-v6.schema.json" -r "$old/pack-core-v4.schema.json"
```
