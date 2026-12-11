# Rustic Trainer `ROADMAP`

当前功能及已知适用条件见[`MODULE_SPEC`](rustic-trainer-SPEC.md)，既有实测覆盖见[实机验证记录](runtime-verification-VERIFICATION.md)。

## 待扩展的实机验证

- **地形与探索**：补测其他渲染地形、陡坡接缝、快速移动与切区时的地形支撑清理。核对屏幕筛选与落点相关复现时，使用[地形射线探针](re4r-debug-TOOLING.md#terrain-raycast-probe)。
- **队友与控制权**：验证场上 Ashley 接管在其他关卡、切区和剧情过渡中的输入、相机与 AI 归还。覆盖队友换装和动作库的长距离跟随、剧情过渡与 Luis 场景。打包版队友生成待覆盖界面操作、读档和切区。
- **敌人生成**：用打包版验证菜单筛选、多目标、跨区域、战斗、死亡、掉落、剧情影响和清理。复核电锯村民和 Brute 的实际持武器与战斗。研究作为独立场景对象出现的动物能否单独创建与回收。
- **运行时 Mod 包**：补测 Luis、控制权交接与切区，核对 Ashley Reshape 与 Iberis 的完整搭配，以及游戏拒绝换装后的恢复。见 [v5 换装验收任务](character-outfit-v5-SPEC.md#验收)。
- **渲染与图表**：覆盖 D3D12 设备重建和不同 HDR/SDR 显示配置，扩大 Stats 与迷你 HUD 在拖动、遮挡、缩放和清空历史时的实机覆盖。
- **界面调试**：补测编辑控件值、列表变化或隐藏窗口后的快照失效、真人输入冲突和渲染器重建后的操作。复现时使用[界面检查命令](re4r-debug-TOOLING.md#agent-ui-inspection)。

## 待演进的协议与能力方向

- **跨场景恢复穿搭**。后续讨论切区、读档和切换操控角色后是否按实际穿戴角色恢复套装，以及资源不可用时的处理。主线、DLC 和佣兵模式是否共享穿搭也待决定。
- **Pack 定义新人物**。后续讨论 Pack 能否提供可生成、可作为队友或可操控的人物。各用途分别评估场景条件、输入与相机交接、队友 AI 和回收行为。
- **将 Pack 路径选择器迁入 Core DLL**。在专用 STA 线程中调用 Windows `IFileOpenDialog`，保留 ZIP 和文件夹选择，将结果异步交回 Trainer 界面，让 Nexus 版也能使用 **Browse…**。实机验收覆盖打开时移交鼠标捕获和键盘焦点、确认或取消后恢复输入，以及 STA 线程完全退出后才允许热重载卸载 Core。确认 Nexus ZIP 内没有 `re4r-pack-picker.exe`，并保留手动粘贴路径入口。[Nexus Mods 发布 `PITFALL`](nexus-release-PITFALL.md)
- **佣兵排行榜与辅助功能**。评估可提交排行榜成绩的场景中，哪些计时、击杀、连击、Mayhem 和通用辅助功能需要暂停。确定行为后，实机验证从主线进入佣兵模式、重载 Core 和退出佣兵模式时的状态切换。[佣兵功能说明](re4r-gameplay-SPEC.md#佣兵模式)
- **自动检查 Trainer 更新**。GitHub 完整版在 Trainer 启动后异步查询 GitHub 最新正式 Release，按 SemVer 与当前版本比较。同一游戏会话内自动检查一次，保留 **Check for updates** 供手动重试。发现新版本时，在现有版本号旁显示包含新版本号的「有新版本」徽标，点击打开对应发布说明，由用户下载和安装。验收覆盖离线、超时和无法解析的版本标签，确保查询期间和失败后均可正常启动、渲染和热重载。Nexus 版先提供当前版本和 Nexus Files 页入口，加入联网检查前先确认平台是否允许。[Nexus Mods 文件提交指南](https://help.nexusmods.com/article/28-file-submission-guidelines)

## 代码结构与可维护性

- **拆分超长单文件**：将超过 2,000 行的核心模块（如 [game/player.rs](../src/game/player.rs)、[ui/player_weapon.rs](../src/ui/player_weapon.rs)、[pack/runtime.rs](../src/pack/runtime.rs)、[ui/mod.rs](../src/ui/mod.rs)、[debug/mod.rs](../src/debug/mod.rs)、[game/world.rs](../src/game/world.rs)、[game/lighting.rs](../src/game/lighting.rs)）按子域继续拆分（类似 `debug/` 已拆出 `saved.rs`、`pipe.rs`、`crash.rs`），把测试与业务实现分离，提升可读性与增量编译速度。
