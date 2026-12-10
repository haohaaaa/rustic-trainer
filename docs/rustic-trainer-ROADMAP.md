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

## 代码结构与可维护性

- **拆分超长单文件**：将超过 2,000 行的核心模块（如 [game/player.rs](../src/game/player.rs)、[ui/player_weapon.rs](../src/ui/player_weapon.rs)、[pack/runtime.rs](../src/pack/runtime.rs)、[ui/mod.rs](../src/ui/mod.rs)、[debug/mod.rs](../src/debug/mod.rs)、[game/world.rs](../src/game/world.rs)、[game/lighting.rs](../src/game/lighting.rs)）按子域继续拆分（类似 `debug/` 已拆出 `saved.rs`、`pipe.rs`、`crash.rs`），把测试与业务实现分离，提升可读性与增量编译速度。

## 首发与发布准备

- 佣兵模式的直接设分和加分已移除，分数只读显示。计时、击杀、连击、Mayhem 和通用游戏辅助仍可能影响对局。首发前决定可提交排行榜成绩的场景如何暂停这些功能，并验证主线进入佣兵、重载 Core 和退出佣兵时的状态切换。参见[佣兵功能说明](re4r-gameplay-SPEC.md#佣兵模式)和 [Capcom 排行榜手册](https://game.capcom.com/manual/re4/zh-hans/ps5/page/13/6)。
- 首发前复核实际公开仓库和 ZIP（已确定采用 [GPL-3.0-only](../LICENSE) 许可，并附带 `epaint_default_fonts` 与 [REFramework MIT 声明](../vendor/reframework/LICENSE)），确认传递依赖许可声明完整、提交历史署名/邮箱及个人路径无误。
- 公开前核对 [RE4R Steam 用户协议](https://store.steampowered.com/eula/2050650_eula_0) 及发布内容的权利；Nexus 上架前核对其[服务条款第 22、24 节](https://help.nexusmods.com/article/18-community-guidelines)的上传承诺和平台授权，并关闭 Donation Points。
