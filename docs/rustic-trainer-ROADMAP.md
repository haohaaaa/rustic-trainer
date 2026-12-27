# Rustic Trainer `ROADMAP`

当前功能及已知适用条件见[`MODULE_SPEC`](rustic-trainer-SPEC.md)，既有实测覆盖见[实机验证记录](runtime-verification-VERIFICATION.md)。

## 待扩展的实机验证

- **地形与探索**：补测其他渲染地形、陡坡接缝、快速移动与切区时的地形支撑清理。核对屏幕筛选与落点相关复现时，使用[地形射线探针](re4r-debug-TOOLING.md#terrain-raycast-probe)。
- **队友与控制权**：验证场上 Ashley 接管在其他关卡、切区和剧情过渡中的输入、相机与 AI 归还。覆盖队友换装和动作库的长距离跟随、剧情过渡与 Luis 场景。打包版队友生成待覆盖界面操作、读档和切区。
- **敌人生成**：用打包版验证菜单筛选、多目标、跨区域、战斗、死亡、掉落、剧情影响和清理。复核电锯村民和 Brute 的实际持武器与战斗。研究作为独立场景对象出现的动物能否单独创建与回收。
- **运行时 Mod 包**：补测 Luis、控制权交接与切区，核对 Ashley Reshape 与 Iberis 的完整搭配，以及游戏拒绝换装后的恢复。见 [v5 换装验收任务](character-outfit-v5-SPEC.md#验收)。
- **渲染与图表**：覆盖 D3D12 设备重建和不同 HDR/SDR 显示配置，扩大 Stats 与迷你 HUD 在拖动、遮挡、缩放和清空历史时的实机覆盖。
- **界面调试**：补测编辑控件值、列表变化或隐藏窗口后的快照失效、真人输入冲突和渲染器重建后的操作。复现时使用[界面检查命令](re4r-debug-TOOLING.md#agent-ui-inspection)。
- **内置 Pack 路径选择器**：实机验收 **Browse…**（ZIP 与文件夹选择）打开时移交鼠标捕获和键盘焦点、确认或取消后恢复输入，以及 STA 线程完全退出后才允许热重载卸载 Core；并验证 Nexus 版可正常使用 **Browse…** 与手动粘贴路径入口。

- **人物语音语言替换**：补测 Ada 的主线实听、连续跨区游玩和完整原生过场，登记可识别的独立角色轨及回退场景。现有常驻对白、原生通讯和单轨试听基线见[人物语音实测记录](audio-VERIFICATION.md#人物语音实测记录)。

## 待演进的协议与能力方向

- **角色身份预设（Identity Preset）与跨场景自动恢复**。将操控角色、Outfit/Pack、骨骼比例、动作库、动作语音和配音语言组合为可保存、切换与导入导出的预设。首批覆盖 Leon、Ashley 和 Ada。以 Ada 游玩 Leon 主线为首个验收场景，核对切区、读档后恢复控制权、穿搭、动作库和配音，并复核切回原角色。切换操控角色时的穿搭归属、所需资源缺失时的回退，以及主线、Separate Ways 与佣兵模式之间的预设共享规则，在扩展覆盖前确定。[Ada 主线](https://www.nexusmods.com/residentevil42023/mods/2618) · [Ada 跨模式穿搭](https://www.nexusmods.com/residentevil42023/mods/1745)
- **拍照模式整合（Photo Mode）**。用一个入口集中自由镜头、摄影灯、动作与表情播放器和 HUD 开关。首版补齐冻结与单帧步进、保存和切换机位、灯光预设的保存与导入，以及角色视线和表情锁定。退出时恢复进入前的游戏状态。后续再支持关键帧与镜头路径，用于录像。
- **手动闪避与翻滚**。调研独立热键触发的主动闪避，保留现有 **Auto Parry / Dodge**。先实测社区模组的动作手感、方向控制、与瞄准和冲刺的衔接，再确定实现范围。[Dodge Roll and Sprint](https://www.nexusmods.com/residentevil42023/mods/496)
- **Pack 定义新人物**。后续讨论 Pack 能否提供可生成、可作为队友或可操控的人物。各用途分别评估场景条件、输入与相机交接、队友 AI 和回收行为。
- **佣兵排行榜与辅助功能**。评估可提交排行榜成绩的场景中，哪些计时、击杀、连击、Mayhem 和通用辅助功能需要暂停。确定行为后，实机验证从主线进入佣兵模式、重载 Core 和退出佣兵模式时的状态切换。[佣兵功能说明](re4r-gameplay-SPEC.md#佣兵模式)
- **自动检查 Trainer 更新**。GitHub 完整版在 Trainer 启动后异步查询 GitHub 最新正式 Release，按 SemVer 与当前版本比较。同一游戏会话内自动检查一次，保留 **Check for updates** 供手动重试。发现新版本时，在现有版本号旁显示包含新版本号的「有新版本」徽标，点击打开对应发布说明，由用户下载和安装。验收覆盖离线、超时和无法解析的版本标签，确保查询期间和失败后均可正常启动、渲染和热重载。Nexus 版先提供当前版本和 Nexus Files 页入口，加入联网检查前先确认平台是否允许。[Nexus Mods 文件提交指南](https://help.nexusmods.com/article/28-file-submission-guidelines)

## 代码结构与可维护性

- **拆分超长单文件**：将超过 2,000 行的核心模块（如 [game/player.rs](../src/game/player.rs)、[ui/player_weapon.rs](../src/ui/player_weapon.rs)、[pack/runtime.rs](../src/pack/runtime.rs)、[ui/mod.rs](../src/ui/mod.rs)、[debug/mod.rs](../src/debug/mod.rs)、[game/world.rs](../src/game/world.rs)、[game/lighting.rs](../src/game/lighting.rs)）按子域继续拆分（类似 `debug/` 已拆出 `saved.rs`、`pipe.rs`、`crash.rs`），把测试与业务实现分离，提升可读性与增量编译速度。
