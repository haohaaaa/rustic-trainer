# Rustic Trainer `MODULE_SPEC`

Trainer 在 Windows x64 上通过 REFramework 提供游戏内操作、DirectX 12 叠加界面和本地调试入口。发行物为可通过 Fluffy 安装的 `dist/Rustic-Trainer.zip`，包含常驻 Loader、Trainer Core、Lua 调试入口和 `reframework/data/rustic-trainer/pack-authoring/` 下的 [Pack 作者工具](pack-authoring-WORKFLOW.md)。安装见[使用说明](../README.md#installation)，构建与热重载见 [`DEV_GUIDE`](DEVELOPMENT.md#build-package-and-hot-reload)。过往验收的场景与版本见[验证记录](runtime-verification-VERIFICATION.md)。

## Core reload

通过 **Debug → Reload Trainer**、**Ctrl+Shift+F12** 或 Debug CLI 可重载 Core。加载器检查兼容性后切换 Core。候选启动失败时恢复上一版 Core。若当前 Core 无法完成清理，加载器取消重载并保留当前版本。常驻 Loader 和 Lua 文件通过常规 Fluffy 安装更新。

切换 Core 时清理 Trainer 的临时覆盖，新 Core 加载已保存的配置并按配置恢复 Debug 入口。游戏内已经生效的持久改动（如背包编辑）保留。ZIP 更新和 CLI 成功判定见 [Debug 重载契约](re4r-debug-SPEC.md#core-reload)。

**验收**覆盖同一游戏进程中成功换代、旧 Core 卸载、候选失败时恢复、清理失败时取消，以及设置与运行时状态的对应恢复行为。

## 功能范围

| 界面                      | 规格入口                                                                                                                                                |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **All**                   | 汇总玩家、武器、背包、世界和杂项功能，支持全局搜索。                                                                                                    |
| **Player**                | [生存、队友与摆拍](re4r-gameplay-SPEC.md#player)，以及本页的[角色控制](#角色控制换装与生成)、[探索落点](#地形支撑与画面落点)和[路点](#路点与场景预设)。 |
| **Weapon**、**Inventory** | [武器](re4r-gameplay-SPEC.md#weapon)和[背包](re4r-gameplay-SPEC.md#inventory)。                                                                         |
| **World**                 | [进度、敌人、相机、灯光、实用工具和佣兵模式](re4r-gameplay-SPEC.md#world)，以及本页的[敌人生成](#角色控制换装与生成)。                                  |
| **Misc**                  | [奖励商店与小游戏](re4r-gameplay-SPEC.md#misc)和本页的[音频](#音频)。                                                                                   |
| **Stats**、**Settings**   | [界面、热键和图表](#界面热键和图表)与[配置和持久化](#配置与持久化)。                                                                                    |
| **Packs**、**Debug**      | [运行时 Mod 包](#运行时-mod-包)和[调试 `TOPIC_SPEC`](re4r-debug-SPEC.md)。                                                                              |

## 角色控制、换装与生成

- **Player → Visibility & Stealth → Control character** 根据当前章节的头身资源和服装目录提供角色。**Switch to …** 在原玩家所在位置附近寻找地面，安置新角色后切换输入与主相机。若游戏重置位置或区域，Trainer 尝试重新放置一次。找不到可用地面或纠正后仍偏离时取消切换。**Warp to original** 使用同一落点判定。**Restore original** 交回控制权后清理临时角色。
- **Player outfit** 跟随当前操控角色，列出本人和可用的 `[Cross]` 服装，显示资源名和预设 ID。**Restore original outfit** 恢复该角色首次换装前的外观。**Skeleton proportions** 和 **Motion bank** 可选择原始、Ada 或 Ashley 预设，切回 **Original** 可恢复原始设置。
- **Player → Visibility & Stealth → Body shape** 提供原版 Body Slide Framework 1.1.3 的 22 个体型滑条。骨骼编辑器支持搜索、筛选已修改的骨骼、等比或逐轴缩放、左右联动及单骨骼重置。面板可暂停调整、预览原始体型，并补偿部分子骨骼的大小。当前玩家和队友按角色保存，**Save config** 保留调整，**Reset body shape** 恢复所选角色的原始缩放。换装或切换角色时，调整应用到新的身体模型。热重载时恢复旧模型的缩放并重新读取已保存的配置。
- **Player → Partner Controls & Posing** 的 **Partner outfit** 沿用当前队友的角色上下文和 AI。**Partner motion bank** 切换身体动作库并保留队友专用动作。换装前恢复当前身体的原库，新队友默认使用自己的原库。**Control current Ashley (experimental)** 接管现有 Ashley 的输入与主相机，**Return to original player** 或热重载会归还控制，原队友可恢复 AI。
- Leon 独处且当前区域具备队友控制与传送能力时，可使用 **Spawn Ashley** 或 **Spawn Luis**，一次保留一名召唤队友（若资源未就绪则安全失败并提示；剧情队友出现或换区时自动清理）。**Remove spawned partner** 清理召唤对象。
- **World → Enemies & 3D ESP → Spawn enemy** 支持按名称或代号搜索，用 **Available in this area only** 筛选，灰项悬停显示阻塞原因。目录可用性随区域资源和场景约束变化。找不到可用地面时不提交生成。Trainer 最多追踪 16 个生成的敌人，同时受游戏自身上限约束。通过 **Remove all spawned enemies** 批量清理。特殊遭遇的首领与部件仍受场景限制。

**验收**覆盖落点失败时取消切换、成功时输入与相机交接、归还时恢复控制及清理、队友 AI 与专用动作保留，以及区域资源不满足时的禁用。场景和跨区限制见[验证记录](gameplay-VERIFICATION.md#角色控制与模型)及[`ROADMAP`](rustic-trainer-ROADMAP.md)。

## 地形支撑与画面落点

- **Player → Terrain support** 默认关闭。靠近可见地面时可独立于 **NoClip / Fly** 使用，根据附近环境网格提供临时近似碰撞。陡坡、快速移动和地表重叠可能产生空隙。
- **Pick on screen** 与 **Laser preview** 区分地面命中、查询不可用和 **Allow sky** 启用后的固定距离回退。**Terrain raycast unavailable** 表示 SDK 查找或地形查询失败，**(SKY)** 标记回退点。
- **Wallhack** 在翻越、翻窗、攀爬或由游戏接管角色动作时暂时将重力和碰撞交还给游戏，待相关动作及着陆阶段结束后恢复。
- **Player → Player Position & Posing → Recover footing（恢复落地）** 依次检查角色脚下、Trainer 在当前区域记录的最近站稳位置，以及游戏保存的恢复点附近。找到可站立的地面后，通过游戏的落地机制移至地面上方并停止坠落速度。Wallhack 在确认接地或超时后恢复。找不到安全落点时提示改用瞄准落点。飞行、位置锁定和动作冻结期间禁用该操作。

**验收**覆盖开启地形支撑后关闭飞行仍可在已验证山坡行走、Raycast 失败和天空回退有不同提示，以及攀爬和落地过程中的穿墙恢复。见[地形实测](gameplay-VERIFICATION.md#地形支撑与探索)。

## 路点与场景预设

- 路点保存位置和可用的朝向，可从当前玩家、队友或屏幕落点创建。可改名、删除，并将玩家或队友传送到路点。3D 圆环可显示所选路点或全部路点。
- 场景预设分别引用玩家与队友路点。**Capture Current** 为当前可用角色创建路点并绑定到新场景。**Apply** 传送具备传送能力且已绑定有效路点的角色。删除路点会清除引用它的场景绑定，删除场景会保留路点。
- 路点和场景编辑自动保存到 Trainer 数据目录的 `waypoints.json`。

**验收**覆盖坐标和朝向的保存与回读、单角色场景的应用、删除路点后清除对应绑定，以及 Core 重载后仍能读取已保存的路点和场景。

## 界面、热键和图表

- 搜索栏的 **Clear** 固定在输入框旁，搜索为空时禁用。**Settings → Config → Disable all…** 在有功能启用时可用，确认后将运行中的玩法设置恢复为默认值。
- **Settings → Display → Screen center marker（屏幕中心标记）** 默认关闭，可选细十字、圆点或空心圆。开启后固定显示在屏幕中央，隐藏 Trainer 窗口后仍显示，与武器、瞄准状态和激光束独立，不表示命中位置。用 **Save config** 保存选择，**Reset UI** 恢复关闭。旧版步枪准星设置不会开启该标记。

- 功能卡片按内容区可用宽度和字号自动排成一至三列。单列保留分类顺序，多列将卡片依次放入当前最短的一列。搜索结果沿用同一布局规则。卡片内的控件随列宽换行，滑条和数值框完整显示，功能卡片区仅沿纵向滚动。Stats、Settings、Packs 和 Debug 的独立面板使用全宽。
- Trainer 默认使用 **Light** 主题。标题区域或 **Settings → Display → Theme** 可即时切换 **Light / Dark**。用 **Save config** 保存主题选择，**Reset UI** 会恢复默认主题。
- **多语言与自适应标签栏**：界面以英文原文（`en`）为默认兜底，其余语言（随包提供 `简体中文`、`繁體中文`、`日本語`、`한국어`、`Español`、`Français`、`Deutsch`、`Italiano`、`Português`、`Polski`、`Русский`、`Tiếng Việt` 等 12 份从左到右语言文件）统一存放在 `<data_dir>/locales/*.json` 并由运行时动态扫描加载；首次未保存配置时按 Windows `GetUserDefaultUILanguage()` 自动选择；顶栏和 **Settings → DISPLAY → Language** 可即时切换，设置页提供 **Rescan languages** 刷新。翻译与搜索关键词按 `locale.schema.json`（`meta` / `strings` / `search` / `prompts`）组织；点击语言选择末项 **Copy AI translation prompt** 才按需向 `<data_dir>/locales/` 导出 `_template.json` 与 `locale.schema.json` 并复制单句翻译提示词。`SystemSegoe` 预设自动回退繁中、日文与韩文系统字体。首次打开窗口的默认宽度按当前语言标签栏总宽自动计算；窗口拉宽时标签均分多余宽度，拖窄时自动换行。
- **搜索过滤与高亮**：功能搜索与 Packs 搜索支持忽略拉丁字母重音/声调符号、按空格分词、忽略空格/连字符/下划线的紧凑匹配（如 `autosave` ↔ `Auto-save`、`freecam` ↔ `Free Camera`）、单单词 ASCII 首字母对齐子序列（覆盖率 ≥ 50%，不跨双词跳字符匹配）、前缀容错（`>= 4` 字符允许 1 个错字），以及有界 Damerau-Levenshtein 容错（相邻换位算 1 次编辑：`4..=7` 字符容错 `1`，`>= 8` 字符容错 `2`），同时匹配英文关键词与当前语言的 `search` 数组（含本地译文及拼音/罗马音等拉丁字母关键词）。功能搜索按相关度得分降序排列卡片并在顶部提示命中数，标签高亮按“精确子串 → 紧凑匹配 → 单单词子序列字符 → 单单词错字 → 双词连写子序列/错字/前缀”逐级回退。卡片标题未直接高亮时，标题旁显示并高亮 `match: <关键词>` 标签；依赖隐藏同义词的控件可通过 `hl_alias` 直接高亮对应行（如搜 `spawn` 时高亮 `Studio Lights`）。**World → Free Camera** 与 **Misc → Gameplay & Minigame Helpers**（与 **Extra Content Shop** 分离）均以独立卡片展示，避免搜索时混入无关控件。
- 叠加层随游戏原生渲染模式自动切换输出编码：SDR 下按 sRGB 输出，16 位浮点 scRGB 下按线性光输出，开启游戏原生 HDR 的 10 位输出下按 HDR10（Rec.2020 / ST.2084 PQ，200 nit 白点）输出；仅作用于 Trainer 叠加层，不改变游戏本体画面与 REFramework 原生界面。
- 标题区域集成于工具栏顶部（含关闭按钮），并显示版本、Core 加载时间（悬停含构建时间）与运行状态。默认用 **F2** 呼出，**Settings → Hotkey** 可改键。**Display** 可调整 `75%–250%` 缩放、`11–26 pt` 字号、`15%–100%` 待机透明度与 `75%–300%` 虚拟光标大小（默认 `125%`），选用预设或自定义字体文件，并查看字体加载状态。**Reset UI** 恢复界面默认值。自绘虚拟光标随窗口边缘缩放与文本输入状态切换形态，窗口外侧 `10 pt` 缩放热区与缩放光标同步纳入叠加层命中判定。
- 界面聚焦时，3D 游戏内按首次 **Esc** 或点击窗口外进入待机，退焦点击不传入游戏。待机时窗口外输入可控制游戏，点击回叠加界面会恢复焦点并拦截该次点击，再按 **Esc** 隐藏窗口。游戏菜单上的窗口外点击仍按菜单规则处理。
- 功能热键在相应控件旁绑定，可用于一键回满生命值、自由相机和机位锁定、隐藏玩家、潜行、冻结队友或玩家动画、冻结全部角色、冻结敌人、快速存档、飞行和落点操作。界面提示键位冲突。
- 功能热键可显示 **On / Off**，主窗口隐藏时反馈仍可见。**Hotkey sound** 默认关闭，开启后可为 **On sound** 和 **Off sound** 分别选择菜单音或 **Silent**，并用 **Preview** 试听。
- **Stats** 显示帧率、帧时、HP、DPS、动态难度、雷达和移动轨迹，可调整图表高度和雷达范围（主面板与迷你 HUD 的 `FPS / Avg / 1% Low / Frame ms` 数字按约 `350 ms` 窗口平滑节流刷新；性能与游戏内时序图表均逐帧采样并保留 `3600` 帧，**Performance** 卡片与迷你 HUD 默认启用基于两级因果 EMA 的 **Smooth** 曲线平滑，原始逐帧样本仍完整保留）。雷达可随玩家朝向旋转，或固定为上北。图表支持平移和缩放，**Follow latest** 恢复跟随，**Reset history** 清空样本及视图。横轴为重置后的秒数，暂停采样或数据不可用时留白。迷你 HUD 可分别启用 **FPS**、**DA**、**DPS** 和 **Radar**，并指定屏幕角落。主窗口隐藏时迷你 HUD 仍可显示，重合时主窗口优先接收输入。

**验收**覆盖一至三列切换时滑条、数值框和按钮的显示与操作，功能卡片的纵向滚动，原生 HDR 与 SDR 切换时叠加层的色彩和亮度表现，聚焦、待机与隐藏之间的按键和点击流向，配置持久化，以及图表跟随、暂停留白和重置。[布局验证记录](overlay-debug-VERIFICATION.md#功能卡片布局) · [HDR 验证记录](overlay-debug-VERIFICATION.md#原生-hdr-叠加层)

<!-- spec-tasks -->
```json
{
  "tasks": [
    {
      "id": "trainer.feature-card-layout-in-game",
      "title": "在游戏内拖动 Trainer 窗口切换双栏和三栏，核对数值框、按钮及纵向滚动",
      "status": "pending_verification"
    },
    {
      "id": "trainer.hdr-overlay-in-game",
      "title": "在游戏内切换原生 HDR 与 SDR（含 10 位输出），核对叠加层亮度与色彩表现",
      "status": "pending_verification"
    }
  ]
}
```

## 配置与持久化

Trainer 数据目录优先使用游戏可执行文件同级的 `reframework/data/rustic-trainer/`。创建失败时，尝试在 `%APPDATA%/REFramework/<游戏可执行文件名去掉扩展名>/` 下使用相同的相对路径。

**Save config** 保存界面、功能设置和动作收藏到 `config.json`。**Reload config** 重新读取并应用。**Reset config (all off)** 应用默认设置并保存，功能开关回到默认关闭状态。读取配置时优先使用有效的 `config.json`，其次尝试旧版 `display.txt` 的显示设置，最后使用默认值。动作收藏、应用包库路径和编辑包库收藏也会触发配置保存。

**验收**覆盖保存与重新加载、恢复默认值、旧版显示设置回读，以及独立数据文件在配置重置后的可读性。

## 音频

- **Misc → Sound Player** 可浏览当前可用的菜单、角色、武器、对白和环境音。支持 **Rescan**、名称或 ID 搜索、**Pop out** 和停靠。**Previewable only** 在角色和武器列表中筛掉游戏标记为静音的条目。对白按序号和 GUID 区分，已有对白播放时提示稍后重试。
- 鼠标选中音频后可用 **Play** 试听。**Stop** 停止试听，**Restart** 从头播放，**Loop** 重复当前试听。支持的活动事件显示 **Pause** 或 **Resume**，能读取播放位置的事件可定位到指定时间。有已知时长时提供进度条，时长未知时可直接输入秒数。**Requested** 表示游戏接受请求，实际出声取决于资源和混音。
- **BGM** 支持选择游戏原生音乐状态、**Follow game** 及静音和恢复音量。热重载停止试听并恢复 Trainer 改动的音乐状态和音量。
- Leon 的 **Action voice** 支持 **Original**、**Ada** 和 **Ashley**。它使用所选声音角色的语言设置，**Follow game** 使用游戏语音语言。武器和脚步使用原有声音。
- **Player → Visibility & Stealth → Character voice languages** 分别设置 Leon、Ashley、Ada 和 Luis 的配音语言，默认均为 **Follow game**。设置适用于有匹配资源的常驻剧情对白，以及主线原生过场和通讯中可识别的独立角色对白轨。同一段对白里的角色可以使用不同语言，由游戏继续控制字幕和全局语音语言。其他角色、**Follow game**、无法确认说话人或找不到目标语音时，播放游戏原声。保存配置可跨热重载保留选择。旧配置的单一语言值迁移到 Leon。见[语音语言研究](character-voice-language-RESEARCH.md)。

**验收**覆盖对白及环境音请求与停止、试听播放控制和不支持时的界面状态、音乐状态和音量恢复、动作语音切换的实际出声和热重载恢复。涉及人物语音路由时，实听核对同段多语言对白和 **Follow game** 回退，并在热重载后重播原生通讯。见[音频实测](audio-VERIFICATION.md#试听与动作语音)、[人物语音复验](audio-VERIFICATION.md#人物语音复验)与[动作语音 `RESEARCH`](action-voice-RESEARCH.md)。

<!-- spec-tasks -->
```json
{
  "tasks": [
    {
      "id": "rustic-trainer.sound-player-transport",
      "title": "在游戏中复核音频循环、暂停、继续、重新播放和时间定位",
      "status": "done",
      "verification": {
        "result": "passed",
        "verifiedAt": "2026-12-05",
        "kind": "manual",
        "verifiedBy": "haohaaaa",
        "note": "常见使用没问题, 极端情况未知"
      }
    }
  ]
}
```

## 运行时 Mod 包

**Packs** 使用 [Schema 3 `TOPIC_SPEC`](pack-protocol-v3-SPEC.md) 定义的清单协议。当前受支持的官方换装扩展为 `std.character_outfit.v5`，字段和行为见 [v5 换装 `DETAIL_SPEC`](character-outfit-v5-SPEC.md)。

**Library settings** 可设置和收藏包库目录，用 **Apply & Scan** 切换包库，用 **Rescan** 刷新当前包库。**PACK LIBRARY** 顶部提供 **Copy AI pack prompt** 一键复制当前语言的单句提示词，指向本地 `pack-authoring/` 文档、`re4r-pack.exe` 与当前包库目录，并提示 AI 先询问已有 Mod 位置。**Outfits** 和 **Resource mods** 可按名称、ID 或作者搜索。包库接受文件夹和 ZIP，也可通过[定点校验](pack-protocol-v3-SPEC.md#校验提交与验收)检查尚未放入库中的包。清单编辑器可用 [Pack JSON Schema](pack-protocol-v3.schema.json) 做静态检查。

独立 [Pack 作者 CLI](pack-authoring-cli-SPEC.md) 提供模板创建、离线定点校验、包库校验、清单查看、资源组合规划和 ZIP 打包。

**Outfits** 对选中的 **Player** 或 **Partner** 操作，可装备整套装扮、向当前装扮应用部件或还原装扮。当存在已装备服装、待还原状态或部件替换，且列表向下滚动超过顶部 **CHARACTER** 卡片时，顶部会固定显示吸顶还原栏，提供 **Restore original** 与 **Back to top**；已通过部件替换应用到当前装扮的选项卡和可复用部件也可直接在原地点击 **Undo replacement**（或撤销图标）撤回。换装包可通过独立预制体路径请求即时换装。

**Resource mods** 用 **Enable** 和 **Disable** 控制独立的资源替换包。替换按游戏资源路径生效，作用于所有读取该路径的角色或场景，无需选择穿戴者。启用人物相关的资源替换包后，当前装备的服装预设保持原样。替换在游戏随后读取对应资产时生效，已缓存的网格、贴图或动作库可能需要重进场景才会更新。

**Outfits** 和 **Resource mods** 用独立卡片显示各条目。条目的操作、预览和选项都在各自边框内；预览图库随可用宽度自动换行，含预览图的选项组将无图选项置顶紧凑换行、带图卡片按列宽以自适应瀑布流排布，无需横向滚动（**Hide preview** 仅折叠预览而不影响已选装扮）。点击任意预览图可打开独立可拖动、可四边缩放的浮动预览窗口，支持指针处滚轮缩放、拖拽平移、**Fit** / 双击居中、**1:1** 原尺寸、**Previous image** / **Next image** / 方向键翻页、多图底部居中缩略图条点击切换，以及 **Esc** / **×** 关闭。已装备的套装、已应用的补丁和已启用的资源包使用强调边框。

不同启用项对同一游戏路径引用同一来源时可共享文件，来源不同则报告冲突并保留当前状态。资源包写入受管理的游戏路径，保留包库文件。

一个人物包可发布多个装备入口。换装补丁可按当前装扮选择分支，添加、隐藏或替换部件，撤销时恢复上一次实际穿戴的状态。角色表现可随装扮选用并还原。用户可保存、导出和导入搭配，规则见[角色表现与搭配分享](character-outfit-v5-SPEC.md#角色表现与搭配分享)。

**验收**按 [Schema 3](pack-protocol-v3-SPEC.md#校验提交与验收)和[人物换装 v5](character-outfit-v5-SPEC.md#验收)的要求检查。实机证据按[实际验证的扩展版本](runtime-packs-VERIFICATION.md#运行时-mod-包)理解。
