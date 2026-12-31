# `atelier-recolor` 维护交接文档（v1.1.0）

> 本文档为 `atelier-recolor` 的独立维护交接说明，可脱离历史会话与开发记录单独阅读。

## 1. 当前发布版本与支持范围

- **包身份与版本**：`atelier-recolor` `1.1.0`（Pack 4 RC1 / `std.character_outfit.v6` / `re4r-outfit` v2）。
- **包内新增资源**（相对 `1.0.0`）：
  - `assets/silk/crimson_albm.bin` → `atelier/hair/tex/hair_crimson_albm.tex.28`
  - `assets/silk/crimson_nrmr.bin` → `atelier/hair/tex/hair_crimson_nrmr.tex.28`
  - `assets/frost/crimson_albm.bin` → `atelier/hair/tex/hair_crimson_albm.tex.28`
- **入口与依赖支持矩阵**：

| 入口 ID                              | 依赖声明                                                                                                             | 支持目标            | 支持角色分支（外观 / 槽位）                                             | 支持的发色与效果                                                                                                                                                                                                          |
| ------------------------------------ | -------------------------------------------------------------------------------------------------------------------- | ------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `hair_sheen`（公开端口 `dye`）       | 入口级 `atelier-hair: ["^1.0.0"]`；仅当选用 `palette=extended_1_1` 及其匹配规则时额外要求 `atelier-hair: ["^1.1.0"]` | `player`、`partner` | `valerie`（`900101` / 槽位 `9108`）、`celina`（`900202` / 槽位 `9107`） | `palette=classic`（默认）：`atelier-hair 1.0.0` 与 `1.1.0` 的 `black`、`blonde`、`white`；`palette=extended_1_1`：`atelier-hair 1.1.0+` 的 `black`、`blonde`、`white`、`crimson`。均支持 `silk_sheen` 与 `pastel_frost`。 |
| `scalp_blend_local`（O6.2 本地例外） | 入口级 `atelier-hair: ["=1.0.0"]`（精确版本，未扩展至 `1.1.0`）                                                      | `player`、`partner` | `valerie`（`900101` / 槽位 `9108`）、`celina`（`900202` / 槽位 `9107`） | 仅 `atelier-hair 1.0.0`；`soft_blend` / `sharp_edge`。在 `atelier-hair 1.1.0` 下按 P8 局部不可用，不阻断 `hair_sheen`。                                                                                                   |

- **公开契约变化（`1.0.0 → 1.1.0`）**：
  - 入口 `hair_sheen` 新增单选组 `palette`（`default: "classic"`，选项 `classic`、`extended_1_1`），并将原位于 `finish` 选项内的 `edits` 迁移至 4 条 `rules`（`(finish, palette)` 全覆盖，每次命中精确产生 1 条 `override`）。
  - 已有调用中：`finish` 组及选项 ID、`valerie`/`celina` 分支 ID 与匹配条件、入口级依赖 `^1.0.0` 均未改变；旧版仅含 `{"finish": ...}` 的分享在 X3 兼容模式下会补值 `palette="classic"`，在确认差异后可原样重放。
  - 入口 `scalp_blend_local` 与 `1.0.0` 逐字一致，零变更。
  - 本包仍不导出 `exports.layers` / `exports.parts` / `exports.profiles` / `exports.dimensions`。

## 2. 必须保持的历史行为（不可破坏清单）

在 `atelier-recolor` 主版本 `1.x` 内，以下契约受 P3.5 保护，**不得静默破坏**：

1. **禁止把 `1.1+` 新色纹理直接并入 `sheen_silk` / `sheen_frost`**：
   - Pack 4 P7 要求公开端口重绘的**全部展开路径都必须存在于目标安装版本的 `replaceable.dye` 内**。
   - 若将 `hair_crimson_*` 直接放入 `classic` 使用的层，所有停留在 `atelier-hair 1.0.0` 的玩家即使只使用 `black/blonde/white` 也会全部被硬拒绝。
2. **禁止把 `palette` 的显式默认值从 `"classic"` 改为 `"extended_1_1"`（或删除显式默认值）**：
   - 删除显式 `default` 违反 P3.5，且会导致 X3 对 `1.0.0` 旧分享（如 `ordered.json`）拒绝补值并退回手动迁移。
   - 将默认值改为 `"extended_1_1"` 会直接破坏 `atelier-hair 1.0.0` 用户的旧用法与旧分享重放。
3. **保留全部既有公开 ID 与路由**：
   - 入口 ID `hair_sheen`、`scalp_blend_local`；分支 `valerie`（`900101`/`9108`）、`celina`（`900202`/`9107`）；组 `finish`（`silk_sheen`/`pastel_frost`，默认 `silk_sheen`）、`palette`（`classic`/`extended_1_1`，默认 `classic`）、`mask_style`（`soft_blend`/`sharp_edge`，默认 `soft_blend`）；目标 `["player", "partner"]`。
4. **保持 `extended_1_1` 的累积全色语义**：
   - `extended_1_1` 使用 `["sheen_silk", "sheen_silk_crimson"]` / `["sheen_frost", "sheen_frost_crimson"]`（覆盖全部 4 色而非仅绯红），避免玩家从旧色切换到绯红时因单批编辑重放陷入死锁（先改发色或先改重绘均因交集为空而失败）。后续若 `atelier-hair 1.2+` 新增颜色，应继续采用**增量层 + 累积 `palette` 档位**（如 `extended_1_2` 依赖 `^1.2.0`）。

## 3. 有意保留的设计差异及其原因

1. **`pastel_frost` 永久仅替换底色（Albedo Only）**：
   - **原作者长期决定**：霜色刻意不提供法线贴图（`*_nrmr.tex.28`），以保留头发自身法线。**即使未来美术提供霜色法线图，也不得修改 `pastel_frost` 的语义**；如需“带法线的霜色”，应另建新选项（如 `crystal_frost`）或另行版本规划。
   - **协议依赖**：该效果依托 O6.1（同一端口后批次完整取代前批次，未提供通道回退至目标实例普通映射）。因此先涂 `silk_sheen` 再叠 `pastel_frost` 时，法线会正确恢复为 `atelier-hair` 原始法线，不会残留 `silk_sheen` 的法线。
2. **`scalp_blend_local` 刻意不扩展至 `atelier-hair 1.1.0`**：
   - `hair_scalp_mask.tex.28` 在 `atelier-hair 1.1.0` 中仍未进入任何公开 `replaceable` 端口，继续使用 O6.2 本地例外必须逐版本精确锁定（单项 `=完整版本`）且每次经由玩家逐项批准。
   - 本次维护明确维持 `=1.0.0` 不扩展；若未来上游在 `1.2+` 为头皮遮罩开设公开端口，应另开公开端口路径，不得把 `scalp_blend_local` 静默改写成绕过批准。
3. **采用同入口新增 `palette` 组，而非拆分为 `hair_sheen_v1_1` 新入口**：
   - 代价：`1.1.0` 玩家在新建重绘时需主动把 `palette` 从默认 `classic` 切至 `extended_1_1`（多 1 次选择）；旧分享在 X3 重放时会多出 1 条 `palette="classic"` 补值提示。
   - 收益：入口数量保持恒定（不随上游每个次版本膨胀），且已导入旧分享的玩家在升级到 `atelier-hair 1.1.0` 后，可以**原地编辑**旧补丁（先改 `palette → extended_1_1`，再改发色 `→ crimson`），无需撤销重建；从 `1.2.0` 起不再新增任何组或触发 X3 缺值补值。

## 4. 版本兼容承诺（P3.5 / X3）

- **次版本升级（`1.x.0`）**：允许新增增量层、新增 `palette` 档位（须带精确对应上游下界的局部 `dependencies`）和新增对应规则；不得改变 `palette` 默认值、不得收紧 `hair_sheen` 入口级 `^1.0.0`、不得删除或重命名既有 ID。
- **主版本升级（`2.0.0`）触发条件**：若未来决定放弃 `atelier-hair 1.0.x` 支持、将 `hair_sheen` 入口依赖提升至 `^1.1.0+`、移除 `palette` 组或改变 `pastel_frost` 语义，**必须升至 `2.0.0`**，并明确告知用户 `1.x` 分享将转入显式迁移。

## 5. 关键回归用例

每次修改清单后，至少应复跑以下回归矩阵（离线结构 + 语义校验）：

1. **旧版发型库兼容**：`atelier-hair 1.0.0` + `atelier-recolor 1.1.0`：`palette=classic` 下 `black/blonde/white × silk_sheen/pastel_frost × valerie/celina` 全部通过；`palette=extended_1_1` 明确因 `^1.1.0` 局部不可用被拒绝。
2. **新版发型库全量**：`atelier-hair 1.1.0` + `atelier-recolor 1.1.0`：`palette=extended_1_1` 下 `black/blonde/white/crimson × silk_sheen/pastel_frost × valerie/celina` 全部通过，且验证 `pastel_frost` 下 `*_nrmr.tex.28` 来源恒为 `atelier-hair@1.1.0`。
3. **有效失败与恢复对照**：`atelier-hair 1.1.0` 佩戴 `crimson` + `palette=classic` 必须因 P7 交集为空被拒绝（不改变当前装扮）；切换 `palette=extended_1_1` 后通过。
4. **旧分享 X3 重放**：原始 `ordered.json` 在 `(hair 1.0.0 | 1.1.0) × recolor 1.1.0` 下均以 X3 兼容模式（`palette` 补值 `classic`）通过；新分享 `ordered-crimson.json` 在 `hair 1.1.0 + recolor 1.1.0` 下精确通过，在 `hair 1.0.0` 下被 X3 降级检查阻断。
5. **双目标隔离与冲突**：`player` 与 `partner` 同穿 `crimson` 仅重绘一方 → 必须因 P7.3 异源同路径冲突拒绝；`player` 穿 `crimson`+重绘、`partner` 穿 `blonde` 不重绘 → 必须通过（验证未用变体不增添文件）。
6. **O6.1 叠层与撤销**：同实例先 `silk_sheen` 后 `pastel_frost` → 法线回退为头发原法线；撤销后者 → 重放回 `silk_sheen` 法线。
7. **权限与例外**：`scalp_blend_local` 在 `hair 1.0.0` 下保持 `=1.0.0` 且 `local_paths` 精确等于展开键集并排除在 `dye` 端口外；在 `hair 1.1.0` 下不可用。

## 6. 权限边界

- `hair_sheen`：**仅使用** `atelier-hair:hair` 的公开端口 `dye`，无 `local_paths`，不触发 O6.2 本地例外授权，不读写 `hair_scalp_mask.tex.28`。
- `scalp_blend_local`：**仅限** `atelier-hair =1.0.0` 的 `atelier/hair/tex/hair_scalp_mask.tex.28`，必须由宿主在每次应用或重放时向本地用户逐项展示来源与路径并取得明确批准；分享文件与 `unsafe` 标志均不可继承同意。
- 本包不修改 `atelier-hair`、`atelier-outfit` 或原版文件，不声明全局 `overlay`。

## 7. 已知局限与未验证事项

- **已知局限**：
  - 无法在 `hair 1.1.0` 下自动为新玩家默认开启绯红支持，玩家必须手动选择 `palette=extended_1_1`。
  - 无法自动跟随上游 `1.2+` 新增发色：新发色既需要新纹理素材，也需要本包发版新增增量层、`palette` 档位与规则。
  - 由于 `atelier-hair` 对两个角色复用了相同虚拟纹理路径，P7.3 禁止双目标在**同一发色**上呈现不同材质（如一方重绘、一方原版，或一方丝光、一方霜色）。
- **未验证事项（无资产/无宿主环境）**：
  - 物理资产文件（`assets/silk/crimson_{albm,nrmr}.bin`、`assets/frost/crimson_albm.bin`）未随包提供，未执行 P4 文件树/ZIP 存在性与大小写冲突校验。
  - 未在真实游戏构建中验证 `atelier-hair 1.1.0` 的 `.mdf2.32`/`.pfb.17`（尤其是 `hat` 与 `gpu_strand` 变体）是否确实采样 `hair_crimson_{albm,nrmr}.tex.28` 以及霜色实机视觉表现。
  - 未验证虚构槽位键（`9108`/`9107`）、外观编号（`900101`/`900202`）与 `motion_bank`（`valerie_casual_bank`/`celina_casual_bank`）在目标游戏版本中的有效性。
  - 宿主 UI 如何展示局部不可用选项（隐藏、置灰或报错）在协议中未规定，未经实机 UI 确认。
