# 游戏操作验证记录

[返回验证索引](runtime-verification-VERIFICATION.md)

## 地形支撑与探索

- **无碰撞地形补充碰撞**：当前仅保留 native 实现，已在湖边山地完成用户实机行走验证；生成的是近似碰撞，其他场景与切区仍需验证。下面保留历史探索记录。
  - 同日继续通过 JSON-RPC 实测：角色约在 `(413.82, -0.76, 55.50)`；渲染对象 `st46_100_00` 的资源为 `_Chainsaw/Environment/st/st46/st46_100/st46_100_00.mesh`，其同名启用碰撞组件的 `MeshShape` 返回 0 个三角形、空资源路径。附近有实际碰撞的 `EnvironmentOptimPropCol_22` 使用 `_Chainsaw/Environment/sm/sm1X/sm12/sm12_518/sm12_518_08_e.mcol`，返回 150 个三角形；观察到过滤器 layer 9、mask 1。对象名称或包围盒重叠不代表其碰撞覆盖角色脚下。
  - 早期测试盒体报告 ready 但射线未命中；后续通过碰撞过滤器对照解决。不要把 `Ready` 当成碰撞已生效。
  - 后续复查确认测试盒的 `get_BoundingAabb` 覆盖其预期世界坐标。碰撞过滤器使用与 `TerrainAll` 查询相同的 layer 2、mask 0 时，跨帧射线仍未命中；尚不能单凭这个过滤对照断定注册失败。**清理修正**：`via.GameObject.destroy` 是静态方法，不能用 `go:call('destroy')` 替代。使用 `sdk.find_type_definition('via.GameObject'):get_method('destroy(via.GameObject)'):call(nil, go)`，并在后续帧重新枚举确认对象消失。本轮发现前一次的两个 `CodexCollisionProbe20261122` 仍存在，已禁用并按静态方法销毁，复查数量为零。
  - **运行时碰撞已验证**：通过对已有 `EnvironmentOptimPropCol_22` 做射线正对照，发现查询层与被查询的碰撞层不能直接设为相同值。新建 `Colliders` / `Collider` / `BoxShape`，碰撞 layer 9、mask 1 时可被 `ItemCheck`、`SightCheck` 和 `EffectCheckShell` 命中；对 0–15 层逐层测试，layer 1、mask 0 的盒体可被 `TerrainAll` 和 `TerrainDefault` 命中。把 layer 1 的 8×8 米临时水平盒放在角色脚下，用户确认关闭 NoClip / Fly 后能站稳并行走。用户重新开启飞行后，测试平台已用静态 `destroy` 移除，后续枚举确认消失。这是水平平台验证，不代表已经贴合山体。
  - **渲染网格采样已验证**：对附近 `st46_100_00`，用 `via.render.WorldTransformSet.calculate(transform)`、`via.render.MeshIntersectionCalculator.beginCastRay(mesh, transforms)` 和 `castRay(Result, via.Ray, System.Single)` 可命中渲染网格；结束后必须调用 `endCastRay()`。在角色附近以 2 米间距采样 3×3 点，9 点均有命中，本次 `get_LocalPosition()` 高度约 -3.10 至 -4.47 米。结果是网格局部坐标，不能假设其他网格的变换为单位矩阵。可据此研究按当前角色附近的多个渲染网格选取合理表面、将命中点变换到世界坐标，并生成有限数量的可清理、可更新的斜面碰撞；还需验证多层表面、陡坡、接缝、性能及场景切换。不要把采样点或整块水平盒当成已完成的精确地形碰撞。
  - **山面原型实机验证**：对当前 `st46_100_00` 渲染网格采样角色下方 5×5 个点，间距 1 米，在每个点放置半宽 0.51 米、半厚 0.2 米的 layer 1 静态盒体，用户关闭 NoClip / Fly 后确认可以在该区域行走。用户重新开启飞行后，25 个临时对象均已移除并复查为零。此原型固定在生成位置，使用阶梯近似，仅在这一处完成验证，尚未验证移动更新或其他场景。
  - **多网格与坐标注意事项**：角色附近单条竖直射线对 22 个包围盒候选分别测试时，同时命中了多个不同高度的地形、武器、角色身体和其他网格。不能简单选择任意首个命中。`MeshIntersectionCalculator.Result.calculateWorldMatrix(mesh, transforms) * Vector4f.new(0, 0, 0, 1)` 返回的坐标与竖直射线的世界 X/Z 一致；再把 `get_LocalPosition()` 乘进去会重复应用命中偏移。需要以环境资源及合理高度窗口筛选候选，分别处理覆盖、多层表面与角色自身网格，并验证旋转缩放的网格。
  - **跟随原型实机验证**：临时脚本按角色位置维护 7×7 米的碰撞格子，用户确认在当前山上连续行走没有掉落；其后实现扩展为多网格采样。此实验不能推断其他场景、快速移动或切区安全。
  - **native 实现已实机验证并完成坡面与性能优化**：`src/terrain.rs` 通过 native SDK 对附近 `_chainsaw/environment/` 渲染网格联合采样并维护 layer 1 碰撞。实机验证确认独立 `via.physics.TriangleShape` 不受角色控制器支撑会穿透下落，遂采用四角高度拟合的**倾斜 `via.physics.BoxShape` 斜板**（7×7 格点构成最多 36 块 1m×1m 斜板，按坡面法线旋转并沿法线偏移半厚与边缘搭接，解决水平方块上坡卡台阶与下坡反复触发下落接触动作的问题），同时加入脚下零闪烁对象池复用、多网格接缝联合采样、距离自适应陡坡高度窗口、`abi::string_starts_with_ascii_ci` 零分配前缀匹配、复用单份 `CastRayQuery` 与 `150ms` 移动冷却；`pnpm lint:rust` 及 36 项单测通过，用户实机验证上下坡与行走效果良好。其他场景与切场景边界仍建议持续观察。

Wallhack 在梯子或游戏接管角色动作期间暂停，并等相关下落和着陆阶段结束后恢复。在主线 `23300 / 51200` 保持开关开启，已实测两轮 **Climb Up → Drop Down**，确认角色在约 20.95 米的下层地面与 24.45 米的平台之间正常往返，且动作结束后 Wallhack 自动恢复。

主线 `21100 / 40510` 的 **Vault Over** 在修复前卡在 `TerrainAction`，角色控制器的纵向重力为零。热重载后保持 Wallhack 开启，用户在同一窗口复测，Leon 从约 13.47 米高的平台落到约 9.71 米处并回到 `Idle`，Wallhack 随后恢复。

主线 `21100 / 40200` 实测 **Recover footing**。角色在地图下方持续坠落，游戏记录的恢复点低于附近地面约 2.54 米。修复后通过 Trainer 按钮恢复至约 2.66 米高的地面，界面显示 **Footing restored**，接地状态为真，角色回到 `Idle`，Wallhack 自动恢复。

旧功能汇总也记录了屏幕落点修复已实测，未注明该次测试的场景和构建。

## 角色控制与模型

- **人物模型与控制权切换（历史记录）**
  - **当前外观**。在 `cp10_chp3_2` / `st51_400` 通过内置 JSON-RPC 只读检查。唯一的玩家上下文为 `PlayerBaseContext`，`KindID=100000`，头身驱动器均为 `Ch0a0z0`（Leon）。当前预设 `2384654012` 解析到 `_Toxic/ada/cha2/`，人物身体也有正在绘制的 `_Toxic/ada/` 网格。用户确认已开启将 Leon 外观替换为 Ada 的 Mod。可操控 Ashley 的 `110000` 与跟随版 `200030` 的 14 个服装预设及所抽查的预制体路径一致。两者的基础头身预制体在目录里都有登记，测试时尚未加载。
  - **运行时换装已通过 Lua 原型验证**。关闭 Ada 外观 Mod 并重新进入游戏后，正在绘制的 Leon 身体网格为 `cha000_00.mesh`。通过 `CharacterManager.requestCostumeChange(context, costumePresetID, nil)`，从原预设 `2384654012` 切到变体 `3840938514`，再切到 `160198385`。后者实际绘制 `cha002_00.mesh`。请求期间 `get_IsCostumeChanging()` 为真，完成后转为假且 `get_CostumePresetID()` 等于目标。三次调用均使用同一个玩家上下文，`get_ScenarioCostumePresetID()` 始终为 `2384654012`。最后恢复原预设，绘制的网格路径与基线一致。
  - **Rust 同角色与跨角色换装已实现并实机验证**。在 **Player → Visibility & Stealth → Player outfit** 提供角色分组下拉框与对应服装预设列表，并支持 `Restore original outfit`。同角色换装直接经 `ActionRequests` 调用 `CharacterManager.requestCostumeChange(player, preset, nil)`；**跨角色换装**（如 Leon 换穿 Ada `200031`、Ashley `110000`、Luis `200032`、Merchant `200034`、Mercs `380000` 等）将源角色目录中的 `CostumeManager.Preset.Datas` 经 `DictionaryCatalog::register(u32, Datas)` 临时注册到当前玩家 `DataList` 的交替合成 ID（`0xF000_0001` / `0xF000_0002`）再提交原生换装请求，切换完成或还原后自动 `unregister` 清理旧合成 ID。已在 `cp10_chp3_2` 经热重载（`generation: 3`）+ `ui click` + 4K 截图实机验证 **Leon → Ada（`cha200_00`）→ Ashley（`cha100_00`）→ 恢复 Leon** 均渲染正常且无崩溃。复现脚本保存在 [Lua 参考](../lua/reference/player-outfit.lua)。
  - **Rust 原生跨角色换控制权与无损切回已实现并实机验证**（`game/player_control.rs` + `game/hooks.rs`）。在 **Player → Visibility & Stealth → Control character** 动态扫描当前章节 `CharacterInstanceCoordinator` 的 `HeadCatalog`/`BodyCatalog` 与 `CostumeManager`，发现主线可用原生可控角色（主线 `cp10` 直接支持 **Ashley (Playable)** `ch0_a1z0` / `110000`，并在检测到 `380000` 服装目录时动态构造 `_Mercenaries/AppSystem/Character/ch3a8z0/ch3a8z0_{head,body}.pfb` 的 `share.PrefabController` 注册进目录，实现主线一键切换原生可控 **Ada (Playable)** `ch3_a8z0` / `380000`）。点击 **Switch to …** 后按 `addRefHead` / `addRefBody` / `CostumeManager.addRef` → `generateDynamicContextID` + `requestCreateHead/Body` + `requestSpawn` → 在原主角 X/Z 上方放置新角色并同步 StageID/SpaceID → 调用 `CharacterManager.requestControl(id, Player_1=0, -1)` 将控制权与 `MainCameraController` 完整切换至新角色（拥有真实原生骨架、体型与动作库），且 `Player outfit` 自动跟随当前受控角色。**无损切回与删除**：通过 `crash-latest.json` + `llvm-objdump` 反汇编定位到切回闪退的根因为 `share.PauseManager::isPausedUpdate(via.GameObject)`（`0x1415BD8FC`）在控制权移交时未判空解引用空 `GameObject`；现已在 `hooks.rs` 安装原生空指针保护 PreHook（`pre_guard_pause_manager_null`），并补充 `rebind_camera_to_base`（`CharacterHeadUpdater::setCameraController(MainCameraController)`），使 **Restore original** 的两阶段安全回收（阶段 1：`releaseControl` 等待 `getControlTarget(0)` 回归原主角、重绑主相机并宽限 300ms；阶段 2：`requestSuspend` + `requestDestroyHead/Body` + `releaseHead/Body/Costume` 彻底删除临时角色）。已在 `cp10_chp3_2` 实机验证 **Leon → Ashley / Ada（`ch3a8z0`）→ 切回 Leon 并彻底删除临时角色（`player_count: 1`）** 全链路闭环。
  - **运行时骨骼比例重映射与原版 Ada 动作库热替换（`Skeleton proportions` + `Motion bank`）**：旧记录描述这两项能力用于主线跨角色换装。其实现记录如下。
    - `Skeleton proportions`（`Original` / `Ada` / `Ashley`）：在 `chainsaw.PlayerBodyUpdater::lateUpdate` PostHook 中将 `ch0CommonJointMap.jmap` 全身 49 根骨骼（含躯干、手臂、手掌、全部指骨、腿部、脚踝及 `L/R_Toe` / `L/R_ToeEnd` 位移与静息旋转）实时重映射至实测原版 Ada / Ashley 女性比例。
    - `Motion bank`（`Original` / `Ada (cha8)` / `Ashley (cha1)`，`game/motion_bank.rs`）：经 `REFrameworkResourceManager::create_resource` + `REFrameworkResource::create_holder` 加载原版内置 `_Mercenaries/Animation/ch/cha8/motbank/cha8.motbank`（16 个 `cha8_*.motlist`）或 `_Chainsaw/Animation/ch/cha1/motbank/cha1.motbank`（24 个 `cha1_*.motlist`），仅替换 `DynamicMotionBank[0]` 并调用 `via.motion.Motion::setupMotionBank()`（保留 `DynamicMotionBank[1..N]` 的武器动作库）；切回 `Original` 或重载时自动恢复并释放缓存的原 `MotionBankResourceHolder`。

已在主线 `22300 / 47200` 用打包版实机验证 Ashley 自身换装、换成 Ada 外观、切换 Ada 和 Ashley 动作库，以及手动还原和热重载自动还原。实测 Ada 网格挂载到同一个 Ashley 队友上下文，动作库切换保留队友专用 Bank `1002`，还原后恢复 44 个活动 bank 和 1 个动态槽，并清理临时服装预设。长距离跟随、剧情过渡和 Luis 场景仍待验证。

已在主线 `22300 / 47200` 实机验证走路、跑步、衣柜交互和手动切回。重进关卡后也验证了接管期间热重载会自动归还输入和相机，同一个 Ashley 恢复 AI 并继续跟随 Leon。其他关卡、切区和剧情过渡仍待验证。当前实验入口支持 Ashley。

Ashley 与 Luis 的队友生成 Lua 原型均确认能出现并跟随。Rust 版记录的条件为 Leon 独处、章节 `23200`、场景 `51101`。

## 敌人生成

- 灰色是当前会话动态检查的结果或明确的安全限制，不等于游戏完全没有该生物；指针悬停可查看原因。在一个城堡关卡中，乌鸦 `81101`、鸡 `81102`、老鼠 `81103`、黑鲈 `81108` 均缺少角色生成所需目录项，而场景内分别发现 `GmCrow`、`GmMouse` 和 `GmFish` 实例。它们可能需要场景对象的独立生成路径，尚未验证；当前菜单不能因此生成这些动物，也不能推断鸡在该场景已加载。
- 在 `cp10_chp3_2` / `st51_101`，场景有 85 个 `EnemySpawnParam`，测试前已注册敌人为零。对照场景的生成配置和头部、身体、服装目录，选用普通教徒 `ch1c0z1`（`CharacterKindID=200001`，服装预设 `1002902302`）。
- 复用队友原型的游戏原生流程。先引用头部、身体和服装资源，确认预制体就绪，用 `generateDynamicContextID` 分配 ID，再按 `Dynamic` 用途请求创建头部、身体并提交 `requestSpawn`。跨帧检查 `EnemyContextList` 和 `get_Setupped`。实测成功注册为 `chainsaw.Ch1c0z1Context`，可读取 810 HP。
- 初始坐标为 `(0, 0, 0)`。用 `TerrainAll` 射线取得 Leon 约 5 米外的地面，再同步角色上下文、Transform 和 CharacterController，用户确认看到了教徒。将身体 `TimeScale` 设为 0 后，敌人位置仍发生变化。实测期间玩家 HP 保持 1960，攻击、死亡、掉落和剧情触发待单独验证。
- 清理时恢复测试对象的身体时间倍率，随后按动态 ID 调用 `requestSuspend`，销毁该次头部和身体请求并释放资源引用。下一轮枚举确认敌人数量恢复为零，角色 ID 及两个实例请求均已释放。
- 同一区域用 Lua JSON-RPC 逐个核对全部 39 项。23 种在移到地面后通过当时的网格绘制标记检查。`ch1b7z0` 与 `ch1fcz0` 的网格及服装已加载，但身体根 GameObject 的 `DrawSelf` 为 false。只恢复这两个动态角色的身体根绘制后，分别确认了 3 个身体网格和 8 个身体网格可绘制，子部件仍按游戏原有标记显示。25 种均逐个回收，最终敌人列表为零。
- 电锯村民 `ch1d1z1` 的 `wp5300` 和 Brute `ch1c8z0` 城堡预设的 `wp5830` 已通过 Lua 验证并接入 Rust 装配。其他 Brute 预设跟随原版装备设置。仍需通过打包版检查实际持武器、战斗和清理。
- 特殊首领和部件保留场景限制。Saddler – Appendage `ch1fdz0` 属于 Leon 主线终战，独立生成时不能获得完整遭遇状态。狗 `ch1d2z0` 和飞虫 `ch1d3z0` 已分别命名为 Colmillos 和 Novistador。

## 装备与进度

- 主线 `22300 / 47200` 实机验证了穿透 `99`、暴击 `100`、零散射 `0`、弹匣扩容和 50x 射速。
- 同场景实机验证随身商人、`repair_price=0`、XXL 手提箱、全 37 挂件发放、60m 吸物（16 件）和重载检查点。
- 2026-12-05 已在对应实机场景完成玩家、队友、战斗、进度、相机、摄影灯、载具、靶场与佣兵控件及恢复行为的验收，详见 [游戏操作 `DETAIL_SPEC`](re4r-gameplay-SPEC.md#验收)。

## 动态 AI 与难度

- 2026-12-27（`gen 14`，`PID: 34820`）：新增 [dynamic_ai.rs](../src/game/dynamic_ai.rs) 与 **World → Dynamic AI & Difficulty** 卡片（`Chill` / `Vanilla` / `Nightmare` 预设、`Las Plagas` `Default / Never / Always` + `No limit`、`Attack CD` `0.0x..=4.0x`）。已完成离线单测（`cargo test` `170 passed` 含窄屏/大字号布局检查）、`pnpm smoke`（`error_logs=0`）以及实机日志确认 `DynamicAI: installed 4/4 hook(s).`（`lotteryParasiteAppearance`、`getRestrictNum`、`getRankAttackHitNoAttackTime`、`getRankSignActionNoAttackTime`）。实战击杀出虫率与进攻频率体感待后续战斗场景人工复核。
