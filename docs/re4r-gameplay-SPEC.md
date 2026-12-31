# Rustic Trainer 游戏操作 `DETAIL_SPEC`

本页按游戏内控件记录操作结果。功能可用性取决于游戏模式、当前角色、场景和可用资源。主界面、角色切换、地形、路点、音频和持久化见 [Trainer `MODULE_SPEC`](rustic-trainer-SPEC.md)。

## Player

| 控件区域                                | 行为                                                                                                                                                                                                                                                                                                                                                                                                              |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Health**、**Partner (Ashley & Luis)** | 显示可用角色的当前和最大生命值，支持设定当前值。**Restore full health** 一次补满存活玩家的生命值（支持绑定快捷键），**Keep health full** 持续补满存活玩家的生命值。玩家 **God mode** 可防止受伤，**Partner God mode** 为当前队友防伤并补满生命值。                                                                                                                                                                |
| **Survivability & Movement**            | **Player Mayhem** 提升移动速度 35%、射速与换弹速度 50%，并持续补满弹匣。可分别调节步行、奔跑速度和体型。体型快捷值为 `0.4x`、`1.0x`、`2.0x`。                                                                                                                                                                                                                                                                     |
| 防御与体术                              | **No stagger / Anti-grab** 防止受击硬直、击退和抓取。**Easy perfect parry** 放宽完美招架窗口并移除招架冷却。**Auto Parry / Dodge** 在出现攻击提示时尝试自动招架或闪避。**Instant stagger (Melee)** 使受击敌人更容易进入可体术的硬直。                                                                                                                                                                             |
| **Melee on demand**、姿势动作           | 附近敌人可显示 **RoundKick** 或 **Kick** 的原生体术提示。**Include dead** 默认为关闭。**Kick**、**Spin Kick**、**Knife**、**Stomp** 请求相应动作。**Stagger** 与 **Kneel / Down** 分别让约 8 米内的敌人进入硬直或跪倒。                                                                                                                                                                                           |
| **Visibility & Stealth**                | 可隐藏玩家、当前队友、收起或手持的武器，或开启让敌人忽略玩家的 **Stealth / Undetectable**。可冻结头发和布料、控制清洁和湿度、设置 **LookAt**，以及在保持原有 HP 时摆出受伤姿势。游戏原版换装、骨骼比例和动作库见[角色控制与换装](rustic-trainer-SPEC.md#角色控制换装与生成)。                                                                                                                                     |
| **Mesh Parts**                          | 可按角色和网格查找部件，切换单项、独显、按筛选批量显隐或还原，可将面板弹出为独立 Trainer 窗口并停靠回来。                                                                                                                                                                                                                                                                                                         |
| **Player Position & Posing**            | 支持读取、复制或输入坐标，传送到队友、交换两人位置与朝向。可实时调整坐标、显示 XYZ 拖拽轴、锁定全部位置或单轴、面向队友或相机。支持玩家时间倍率、冻结动作、单步和帧定位。**Freeze all characters** 同时冻结玩家、队友和敌人，仍可操作自由相机和灯光。                                                                                                                                                             |
| **Partner Controls & Posing**           | 可调整当前队友的速度、体型、清洁和湿度，防止被敌人抓走，或用 **Rescue partner** 解除抓取并移到玩家前方。支持移动到玩家前方或侧面、双人换位、坐标和朝向编辑、XYZ 拖拽和分轴冻结、动画冻结和单步。可让队友看向玩家或相机，也可让两人面对面。                                                                                                                                                                        |
| **Motion Player**                       | 选择玩家或队友的身体、表情及动作层，从加载的目录搜索或按 Bank ID / Motion ID 播放。支持重扫、收藏、暂停和继续、循环、锁定、倍速、按帧定位和单步。**Reset** 交回所选动作层的控制权。面板可弹出和停靠。                                                                                                                                                                                                             |
| 飞行、穿墙和落点                        | **NoClip / Fly** 可在空中站立和行走。**WASD** 沿镜头水平方向移动，**空格/E** 上升，**Ctrl/Q/C** 下降，**Shift** 加速。在翻越、跳跃或落地期间开启时，会等待原动作结束再进入飞行。进入后经过地面边缘会保持飞行高度。**Wallhack (stairs-safe)** 支持贴随地面穿墙，悬空时可按 **E** 下到地面，启用飞行时该控件不可编辑。**Terrain support** 可视化临时地形支撑。**Laser preview** 预览准星落点，通过 **Apply** 或对应热键执行。**Pick on screen** 随指针预览，左键连续放置，右键或 **Esc** 退出。目标可选玩家、队友或新路点。射线结果见[画面落点](rustic-trainer-SPEC.md#地形支撑与画面落点)。 |

## Weapon

- **Magazine** 显示当前武器的弹匣容量和剩余弹药。可手动设值，**Refill magazine** 一次补至当前容量，**Keep magazine full** 持续补满，包括已经打空的弹匣。
- **Handling & Combat Feel** 可去除后坐力和随机散射、立即收紧准星、启用全自动、增强穿透并强制暴击。武器伤害、弹匣容量、射速和换弹速度倍率为 `1.0x–50.0x`，对应 **1.0x** 可恢复默认倍率。

## Inventory

- **Durability (Knives)** 和 **Body Armor (Vest)** 显示当前耐久，可设置数值、执行一次修复或保持耐久。
- **Items, Upgrades & Item ESP** 可将支持的弹药、手榴弹、草药和资源维持在 999，或用 **Refill All Stacks** 补满已有的可堆叠弹药、草药和手榴弹。支持将手提箱内武器升至最高普通等级、解锁专属升级、扩到 XXL、发放原生 37 个挂件，以及显示指定范围内的 3D 物品标记。
- 可在可操作的游戏场景打开随身商人与仓库。**Free shop, upgrades & infinite stock** 免除购买、修理、升级和对应货币或库存扣减。**Free crafting** 允许在材料不足时合成弹药和手榴弹。
- **Currency** 显示并可修改 PTAS 和尖晶石。**Item Adder (Spawner)** 按类别、名称或 ID 筛选，支持 `1–999` 的数量和自定义物品 ID。武器目录项按单件增减，**Exclusive Upgrade Ticket**（`120867200`）写入宝物栏供商人终极改造使用。部分物品另有预设数量按钮。

## World

### 时间、主线进度与实用工具

- **Time Scale** 调整全局游戏速度，可恢复正常倍率。**Campaign & S+ Assists** 显示、设定和冻结游戏计时，提供归零、减 30 分钟和减 1 小时。可设定存档次数或锁定为 0，切换辅助、标准、硬核、专业难度，设定或归零击杀数，以及锁定动态难度等级和设置 AP、IP。
- **Convenience & Utilities** 的 **Quick Save** 接收槽位 `0–19`（支持绑定快捷键按当前槽位快速存档），可启用专业难度自动存档（同时 Hook `AutoSaveSetting::get_SaveOnPro` 以及 `onHitAutoSave`/`triggerProcess` 前置写 `_SaveOnPro`）。实时过场可手动或自动跳过（读取 `AppEventPlayerInfo._Identifier._ID` 传给 `skipTimelineEvent`）；原生对讲机通讯（**Skip comms** / **Auto-skip comms**）通过 Hook `EventPauseSkipGuiBehavior::lateUpdateOnActive` 在 `eventType == Conv` 且 `canSkip()` 时单次调用原生 `exitConvSkip()`，避免残留 `EventPauseSkip` 锁死 `Esc`/`Tab`。可隐藏游戏 HUD，或在暂停菜单中仅将游戏场景置黑。**Screenshot** 生成当前画面尺寸的 PNG，可选包含 Trainer 界面，并可复制保存路径。默认保存在 Trainer 数据目录的 `screenshots/`。

### 敌人

- **Enemies & 3D ESP** 显示当前敌人数，可筛选场上敌人类型、显示指定范围内的 3D 标记和血条，或改变目标的速度、体型、可见性和 HP 倍率。**Reset modifiers** 恢复这些倍率与显隐的默认设置。
- **One-hit kill** 持续把目标敌人的生命值压到 1。**Set all enemies to 1 HP** 执行一次。支持冻结敌人在原地（可绑定快捷键）或把敌人移到玩家附近。生成、可用性和清理条件见[敌人生成](rustic-trainer-SPEC.md#角色控制换装与生成)。

### 相机与灯光

- **Laser beam（激光束）** 默认关闭，独立于传送落点预览和步枪第三人称开关。支持第三人称瞄准与三款步枪的原生机瞄，命中地形才显示光点。查询不可用、退出瞄准、进入菜单、自由相机或隐藏 UI 时不显示。仅作视觉效果，不预测弹着点。
  - **Laser color（激光颜色）** 默认红色，可选固定颜色。开启 **Rainbow cycle（彩虹循环）** 后，光束和光点每 4 秒同步循环一轮色相。关闭彩虹循环后恢复所选固定颜色。模式、固定颜色和彩虹开关随配置保存。
  - **Muzzle（枪口，默认）** 从枪口挂点沿模型挂点方向绘制。
  - **Scope（瞄准镜，实验性）** 从枪口画到瞄准视线与地形的交点，途中有更近的地形遮挡时截断。瞄准视角不可用时回退至枪口模式。
  - **Pure Scope（纯瞄准镜）** 沿瞄准视线查询地形，从瞄准视角所在位置绘制。瞄准视角不可用时隐藏光束。
  - 上述两个模式支持 SR M1903、Stingray 和 CQBR 的机瞄。无镜时用主相机的视线查询落点。第三人称无镜瞄准时，Scope 从枪口绘制，Pure Scope 从枪上瞄准相机的位置绘制，光束会被沿途更近的地形截断。

- **Camera** 支持 FOV 倍率与偏移、镜头距离和肩部 XYZ 偏移，可设置独立瞄准参数或让瞄准时沿用通用参数。FOV、偏移和瞄准设置各有恢复入口。
- **Third-person rifle aim（步枪第三人称瞄准）** 默认关闭。开启后，SR M1903、Stingray 和 CQBR 无论是否安装瞄准镜，举枪瞄准时均使用第三人称肩后视角。关闭后恢复游戏原有瞄准视角。其他武器和瞄准辅助设置不变。
- **Free Camera** 支持移动、升降、转向、滚转和快慢速，允许调节速度和灵敏度、锁定机位、飞行时冻结玩家、重置滚转，以及将可传送的玩家或队友移到相机位置。移动和转向在 Trainer 退焦或隐藏时操作。过场自由相机另有 [Misc 开关](#misc)。
- **Lighting & Studio Lights** 支持手动曝光、对比度、暗角及其亮度、手电筒、玩家背光、环境灯、太阳、阴影粗糙度、照明距离和灯笼样式。可在玩家或相机位置放置点光源或聚光灯，调整位置、颜色、强度、半径、阴影及聚光角，移动或删除单灯，也可清除全部摄影灯。摄影灯最多 12 盏。**Debug lights (3D + HUD)** 显示灯光诊断，**Dump lights to log** 导出灯光信息到日志。

### 佣兵模式

- **The Mercenaries** 显示模式未加载、运行中或已加载但待机的状态。可在进入模式前设置剩余时间、连击或 Mayhem 计时的冻结开关，以及自动充满 Mayhem 能量。
- 模式加载后显示当前分数，可设定剩余和已用时间（各 `0–5999` 秒）、击杀、当前及最高连击。可用 **+30s**、**+60s** 增时。在剩余时间冻结时手动设值或增时会更新冻结值。可手动充满、启动或结束 Mayhem，Mayhem 计时冻结在 Mayhem 生效时应用。
<!-- ADR -->
- **非目标与刻意移除的功能**（状态：`accepted` · 日期：`2026-12-07`）：佣兵模式的**直接设分与加分（Score modifying）**已刻意移除，分数仅保留只读显示。由于佣兵模式成绩会上传至官方在线排行榜，禁止直接改分以避免影响排行榜公平性及引发 Capcom 方面的合规与法务风险。

## Misc

- **Extra Content Shop (CP & Bonuses)** 可修改 CP 并解锁额外内容商店奖励。
- **Gameplay & Minigame Helpers** 可用 **Loot Vacuum (60m)** 将附近掉落物、货币和宝物移到玩家脚下。**Reload Checkpoint** 请求读取自动存档槽位 0 并通过 `share.MainModeManager::requestToChangeGameState(GameStateInGameCleanup, Argument { NextState: GameStateIngameSetup, Reset: false })` 触发场景重载。**Vehicle God mode** 适用于湖上快艇、矿车和逃生摩托艇。**Cutscene FreeCam unlock** 用于在过场中继续使用自由相机。靶场计时与奖励波可冻结在 99 秒，当前靶场分数可设置为 99,999。
- **Sound Player** 的试听、播放和音乐状态见[音频](rustic-trainer-SPEC.md#音频)。

## 验收

- 通过当前游戏对象与界面读回核对生命值、弹匣、物品、武器倍率和主线统计。区分单次执行与持续覆盖，验证关闭持续覆盖后交回游戏控制。已覆盖场景见[实机验证记录](gameplay-VERIFICATION.md#装备与进度)。
- 用当前有队友的场景核对位姿、显隐、当前角色与动作层。验证单项操作、恢复原状和不具备条件时的控件状态。
- 核对敌人筛选和倍率、相机锁定与归还、摄影灯放置和删除、主线辅助与佣兵设置在对应场景内生效。 瞄准镜、激光和屏幕标记见[相机实测](camera-VERIFICATION.md)。

<!-- spec-tasks -->
```json
{
	"tasks": [
		{
			"id": "rustic-trainer.laser-beam",
			"title": "实测三款步枪的机瞄与光学镜、激光三种模式切换、地形遮挡、天空、切枪和关闭恢复",
			"status": "pending_verification"
		},
		{
			"id": "rustic-trainer.third-person-rifle-aim",
			"title": "实机逐把验证三款步枪带镜和无镜瞄准、切换其他武器、关闭后恢复和 Core 热重载",
			"status": "pending_verification"
		},
		{
			"id": "rustic-trainer.gameplay-control-coverage",
			"title": "在对应实机场景复核剩余的玩家、队友、战斗与进度控件和恢复行为",
			"status": "done",
			"verification": {
				"result": "passed",
				"verifiedAt": "2026-12-05",
				"kind": "manual",
				"verifiedBy": "haohaaaa",
				"note": "完成"
			}
		},
		{
			"id": "rustic-trainer.gameplay-world-coverage",
			"title": "在对应实机场景复核相机、摄影灯、载具、靶场与佣兵控件",
			"status": "done",
			"verification": {
				"kind": "manual",
				"result": "passed",
				"verifiedBy": "haohaaaa",
				"note": "完成验收",
				"verifiedAt": "2026-12-05"
			}
		}
	]
}
```
