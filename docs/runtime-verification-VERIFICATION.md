# Rustic Trainer 实机与离线验证记录

本页迁自旧版 `ROADMAP`。原功能汇总标注更新于 2026-11-25，独立记录按各自注明的构建、章节和场景理解。缺少版本号或日期的记录沿用原有范围。后续验证方向见[`ROADMAP`](rustic-trainer-ROADMAP.md)。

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

## 运行时 Mod 包

**Schema 3 / 人物 v5（2026-12-05）**。从作者工作区重建 24 个包，在独立包库验证清单、部件解析及分支引用。主线 `23300 / 51201` 的游戏 PID 保持 `13140`，新版 Core 热重载后为第 2 代。Trainer 识别全部 24 个包，定点校验通过 Guanxiaoyu 目录、带一层外目录的 Cute Ponytail ZIP，以及引用两个发型包的 Ponytail Strands 分支包。

同场景为 Ashley 装备 The Schoolgirl，再依次装上 Cute Ponytail、Lunafreya，撤销 Lunafreya 后恢复 Cute Ponytail。重扫后保留当前发型和 41 个挂载文件。Ashley 的 GPU 发丝分支请求被游戏确认，之后可换回普通发型并恢复原装。此次通过换装确认和界面状态核对分支，发丝的画面效果待验收。纯资源包 Tights (Black) 启用后挂载 62 个文件，重扫后仍启用且数量相同，停用后清空挂载。 [Schema 3 校验](pack-protocol-v3-SPEC.md#校验提交与验收) · [人物 v5 验收](character-outfit-v5-SPEC.md#验收)

通过 Trainer 保存 The Schoolgirl 与 Cute Ponytail 的组合并导出，读回两个包版本、套装选项和发型分支。删除测试存档后重新导入导出文件，装备时恢复同一套装和一个发型补丁。结束后恢复原装并移除测试存档。

**第 3 代 Core 实机复核**。同场景给玩家和队友分别装备 Ashley Reshape 的黑色和白色变体，核对两个独立部件同时在用，单独还原队友后玩家仍保持黑色。对照组用 Guanxiaoyu 的短裙和长裙触发同路径贴图冲突，诊断列出了双方目标，玩家保持短裙，队友保持原装。

临时验收包同时声明配套部件和体型条件。取消强制试穿后保留原组合，单次确认后装备普通马尾，撤销恢复原组合，再次应用要求重新确认。玩家只换外观时三个角色表现设置保持原值，勾选后切换为 Ashley 比例、动作库与动作语音，恢复原装后三项还原。日志确认 61 个 Leon 动作语音触发改用 Ashley。

**队友动作库还原未通过**。套装可将队友动作库切到 Ashley。还原时界面显示 **Original**，引擎读回却多一个 `cha1_NPC.motbank` 槽位。两轮测试各多一个。只装备同一套装、不勾选动作库的对照也使用同一队友身体，套装还原后槽位列表与该轮测试前一致。此缺陷可通过引擎读回复现。测试结束后移除了两个重复槽位，读回恢复为测试前的一个原版槽位。

**队友动作库还原复验通过（2026-12-05）**。同一游戏 PID `13140`、主线 `23300 / 51201`，热重载到第 4 代 Core 后，Ashley 原装预设 `3840938514` 只有一个 `cha1_NPC.motbank` 槽位。在 `validation/live-library` 的 `v5-live-acceptance#outfit` 卡片上，通过 Trainer UI 完成以下操作并逐次读回动态动作库。

| 操作                              | 动态动作库（按槽位顺序）                 |
| --------------------------------- | ---------------------------------------- |
| 只换外观                          | `cha1_NPC`、`cha1_NPC_Costume03`         |
| 还原外观                          | `cha1_NPC`                               |
| 勾选 Motion bank 装备（两轮）     | `cha1`、`cha1_NPC_Costume03`、`cha1_NPC` |
| 每轮还原                          | `cha1_NPC`                               |
| Motion bank 启用时热重载到第 5 代 | `cha1_NPC`                               |

每次还原均同时恢复原装预设。热重载后旧 Core 已卸载，游戏 PID 保持不变。读回任务为 `f8ff7f9b2418c306cf21b0d61e7b9de0-1` 至 `-8` 及 `21e185c2dc23b1d77fa18f6293f59d05-1`。第 6 代重新打包并热重载后再次完成动作库装备与还原，自动比对角色、原装预设和全部槽位路径完全一致（`faff77df18019b19bb708563bff23f91-1` 至 `-3`）。本轮覆盖槽位与资源状态，实际跟随和动作表现仍需在移动场景中观察。

引擎读回确认 GPU 发丝预设使用发丝预制体，换回普通马尾后只保留普通预制体并关闭该预设的发丝需求，还原时回到原生预设。游戏的 **Hair Strands** 关闭时，原装和合成套装套用 GPU 补丁都出现秃头，普通预制体正常显示。

2026-12-05 用户确认开启 **Hair Strands** 后，Ashley 校服上的 GPU 马尾显示和摆动正常，切换后只显示普通马尾，撤销可恢复 GPU 马尾，最后可恢复原装。[GPU 发丝复核步骤](#gpu-发丝)

同日用户确认只换外观时连续挥刀仍是 Leon 的用力声，仅勾选 **Action voice** 后切换为 Ashley，还原原装后恢复 Leon 的声音。[动作语音复核步骤](#动作语音)

仅在原记录明确标出换装扩展版本时，将结果归到该版本。

**ZIP 加载（2026-12-04）**。在主线 `23300 / 51201` 通过 **Packs → Library settings → Apply & Scan** 识别根目录 ZIP，预览图成功显示，**Enable** 将探针文件挂载到 `natives/stm/`。用带一层外目录的 ZIP 替换原包，**Rescan** 后列表显示新清单，已挂载文件仍为第一版。停用并重新启用后读到第二版，停用时文件清理。带着 ZIP 资源启用再次热重载，游戏 PID 保持 `35180`，Core 从第 `3` 代切换为第 `4` 代，旧 DLL 卸载且探针文件清理。测试后恢复原包库。

在主线 `23300 / 51201` 实测 Guanxiaoyu 能装备并挂载 196 个文件，还原后清除挂载索引。切换双马尾后应用短裙预设保留了发型，左右眼骨骼均有效。文件层测试覆盖外部文件冲突、部分挂载失败的恢复，以及保留其他安装器后来替换的文件。游戏拒绝换装后的服装和资源回滚已于 2026-12-05 完成实机验收。

这组队友测试使用已退役的 `std.character_outfit.v2`，证据只适用于当时的扩展及测试包。在同一关卡用实际 Guanxiaoyu 包验证 Ashley 换装后仍会跟随、玩家与队友同时装备、分别还原和带着两套服装热重载。长短裙同时需要同一路径的不同贴图时，Trainer 报告冲突并保留两人的状态。两人还原后清理资源挂载和索引。Luis、控制权交接和切区仍待实机覆盖。

实机已验证玩家保存的搭配在热重载后可应用给 Ashley。

**Fluffy 人物包转换**覆盖 22 个本地人物归档。共 57 个测试包，其中包含现有 Guanxiaoyu 和三个人物换装示例。全部包及其单项选项通过离线解析。主线 `23300 / 51201` 已截图核对 Schoolgirl 默认外套、No Blazer 和 Lunafreya 跨包发型。实测资源版 No Blazer 自动复用基础层，独立启用冲突包时保留原挂载。切库后可停用来自旧库的资源包。带着跨包搭配热重载时，原服装与资源挂载均能还原。动作资源和主线改造已转换为资源包，实机核验限于人物外观场景。

服装列表区分直接装备与部件复用。主线 `23300 / 51201` 已确认 Ashley Reshape · Pantyhose 的 Black 选项显示 **Equipped**，提供部件和资源的 Ashley Reshape 显示 **Used by current outfit**。

早期 Ashley Reshape 与 Iberis 原型记录中，衣裙开关、行走和物理已实测。Ashley Reshape 独立包使用配套头部后，用户确认颈部色块消失。带配套头身的完整 v4 跨包套装未做实机验证。

主线 `23300 / 51201` 已通过 GUI 从未装备的 Guanxiaoyu 包应用 Twin Tails 到 Apocalypse。读回确认只改变发型槽，撤销后恢复 Apocalypse 发型。

主线 `23300 / 51201` 在同一进程连续 8 轮应用和撤销 Cute Ponytail，并验证了从 Iberis Dress 应用发型、撤销、回原装和再次应用。读回预设确认只有发型槽改变。资源文件就绪后，用游戏的 setter 构建预设，临时对象由原生目录注册时接管，避免手动提升 VM 局部引用。

### GPU 发丝

1. 记下游戏 **Options → Graphics → Hair Strands** 的原值并开启该选项。进入有 Ashley 跟随的主线存档，在包库加载 Ashley 校服套装、GPU 马尾补丁和普通马尾补丁。
2. 在 **Packs → Outfits** 选择 **Partner**，装备 **Ashley The Schoolgirl** 的默认套装，确认显示 **Wearing** 且 Ashley 已换上校服。
3. 对 GPU 马尾补丁选 **Apply to current outfit**。转动镜头并走几步，检查显示与摆动，确认没有秃头、闪烁或双层发型。
4. 应用普通马尾补丁，确认只显示普通马尾。选 **Undo replacement**，确认 GPU 马尾重新出现。最后选 **Restore original** 并恢复 **Hair Strands** 原值。

### 动作语音

1. 在临时包库准备会应用 Ashley 动作语音的人物套装及其依赖。进入 Leon 主线里无敌人的场景，在 **Packs → Outfits** 选择 **Player**，并确认 **Player → Action voice** 已设为 **Original**。
2. 装备套装时保持 **Skeleton proportions**、**Motion bank** 和 **Action voice** 均未勾选，收起 Trainer 并在原地挥刀数次，确认用力声仍为 Leon。选择 **Restore original**。
3. 重新装备同一套装，只勾选 **Action voice**。以相同场景和语音语言反复挥刀，确认用力声变为 Ashley。**Player → Action voice** 应显示 **Ashley**。
4. 选择 **Restore original**，再次确认挥刀声为 Leon，**Action voice** 回到 **Original**。复原原包库，记录任意只在第一刀出现的异常。

## 功能卡片布局

**2026-12-08，离线通过。** Windows 上用 egui 自动验证功能卡片在 11、15、20 和 26 pt 字号及多种列宽下的控件边界。双栏和三栏验证跑步、步行滑条及其数值框处于列内。模拟横向滚轮输入后卡片位置保持稳定，纵向滚动后视口内的控件仍可显示。

```powershell
cargo test --locked --lib ui::
```

最新版的游戏内验证待完成。在 **All** 标签拖动窗口边角切换双栏和三栏，核对 **Walk speed**、**Partner speed**、**Beside me** 和 **3D Enemy ESP → Max range**，然后沿纵向滚动经过这些卡片。

## 原生 HDR 叠加层

**2026-12-08，离线通过。** Windows 上通过 `D3DCompile` 编译 `vs_main` / `ps_main` 着色器，并验证 10 位交换链（`R10G10B10A2`）随 `game_hdr_enabled` 在 SDR 与 HDR10 PQ 之间切换而不改变 RTV 格式，8 位 SDR 与 16 位 scRGB 格式不受该标志影响（3 项单元测试通过）。

```powershell
cargo test --locked --lib dx12::
```

最新版的游戏内验证待完成。在游戏内切换原生 HDR 与 SDR（含 10 位输出），核对叠加层亮度与色彩表现，并确认游戏本体画面与 REFramework 原生界面不受影响。

## 界面、装备、进度与音频

- **Stingray 无镜瞄准（2026-12-12）**：同一 PID 8524、Core 代次 15、章节 23200、场景 51101。无镜第三人称状态 6，开枪后贴花队列版本 1288 → 1290。读取到的弹孔约为 (40.52509, 22.77389, 32.81808)。开枪前最后一次采样中，主相机、枪上瞄准相机和枪口方向线在弹孔的 X 平面上分别偏约 0.010、0.284 和 0.291 个游戏单位。用保存的位姿复查地形时，三条线均先命中 X ≈ 40.458 的碰撞面。此对照覆盖一发 Stingray 无镜射击。

- **Pure Scope（2026-12-12）**：PID 8524，Core 代次 12 → 13，上一代已卸载。World → Camera 从 Muzzle 切换到 Pure Scope，第三人称和激光均开启。Stingray 普通镜、相机状态 6 时，3840 × 2160 画面中镜头起点投影约 (1409, 1006)，视线与地形交点约 (1717, 997)，枪口挂点约 (1499, 1149)。截图 `re4r_1797061585540.png` 中红色光束像素范围为 X 1407–1720、Y 991–1005，与镜头投影一致。无镜隐藏和不读取枪口挂点已通过单元测试，其他镜型待实测。

- **激光模式切换（2026-12-12）**：PID 8524，章节 23200、场景 51101，Core 代次 11 → 12，上一代已卸载。World → Camera 默认选中 Muzzle，切换至 Scope (experimental) 后回读选中状态。Stingray（4401）普通镜第三人称瞄准时，状态为 6，`IsEnableOpticalScope=true`、`IsScopeCamera=false`，截图 `re4r_1797061307410.png` 可见红色光束，玩家确认该场景光点与弹孔吻合。无镜回退、近处遮挡和天空仅通过离线逻辑测试，其他枪型、镜型和场景待实测。

- **普通镜与激光位置对照（2026-12-12）**：PID 8524，章节 23200、场景 51101，Stingray（4401）第三人称、普通镜。代次 9 的弹药计数保持 10，未能触发采样保存。代次 10 改为记录贴花队列更新前后各帧，队列版本 484 → 532，共 24 组、216 帧，同一固定姿态、同一弹孔位置。弹孔贴花坐标约为 (37.87535, 22.82775, 44.95225)。在相同 Z 平面比较，瞄准镜相机和镜头挂点方向线与贴花中心误差均小于 0.00001 个游戏单位，枪口挂点方向线低约 0.104，主相机方向线偏约 0.304。用留存的位姿复查 TerrainAll，枪口和瞄准镜两条射线的首个接触点均在 Z ≈ 43.847，早于贴花所在平面。结果支持此次贴花与瞄准镜视线一致，无法区分同一直线上的计算起点，未验证其他枪型或距离。临时探针已移除。

- **屏幕中心标记（2026-12-12）**：PID 8524，Core 代次 7 → 8，上一代已卸载。实机通过 Settings → Display 检查 Screen center marker，初始为 Marker off，切换 Center dot 后回读为选中，再切回 Marker off。恢复开启第三人称步枪瞄准与激光束。离线测试覆盖旧配置默认关闭、样式保存和各样式绘制位置。

- **枪口激光束（2026-12-12）**：章节 23200、场景 51101、PID 8524，World → Camera 同时开启 Laser beam 和 Third-person rifle aim。第 6 代 Core 以相机方向确定终点，普通镜 Stingray（4401）截图中激光与白色细十字重合，不能跟随模型朝向。热重载至第 7 代后上一代已卸载，改用挂点位置和旋转，瞄准时相机状态为 6、`IsScopeCamera=false`、`IsEnableOpticalScope=true`。截图 `re4r_1797059808957.png` 中激光与中心准星分离，玩家确认符合预期。仅验证此场景下的视觉表现，其他枪型、切换清理、天空和遮挡仍待复核。

- **旧版步枪准星（2026-12-12）**：同一场景、PID 8524，Core 代次 4 的 Stingray 普通镜瞄准实测为 `IsEnableOpticalScope=true`、相机状态 6、`IsScopeCamera=false`，但 `PlayerHeadUpdater.IsHold=false`。代次 5 改为读取玩家相机当前状态，热重载已卸载上一代。通过 World → Camera 开启后，界面检查读到 Rifle reticle 默认值 Thin cross。离线 egui 测试覆盖细十字、圆点和空心圆居中及关闭后无图形，此后已移除与步枪瞄准的绑定，改为默认关闭的独立屏幕中心标记。

- **步枪第三人称瞄准（2026-12-12）**：使用 1.1.0 安装包热重载，PID 8524，Core 代次 2 → 3，上一代已卸载。章节 23200、场景 51101，从 World → Camera 打开默认关闭的 Third-person rifle aim。无镜 Stingray（4401）瞄准时读取到 `PlayerCameraController._CurrentStateParam.State = 6`（Hold），`MainCameraController.IsScopeCamera = false`，松开后回到 0。玩家确认肩后视角正常，截图未见明显准星。带镜场景、其他步枪和关闭恢复另行验收。

- 主线 `22300 / 47200` 实机验证了穿透 `99`、暴击 `100`、零散射 `0`、弹匣扩容和 50x 射速。
- 同场景实机验证随身商人、`repair_price=0`、XXL 手提箱、全 37 挂件发放、60m 吸物（16 件）和重载检查点。
- 2026-12-05 已在对应实机场景完成玩家、队友、战斗、进度、相机、摄影灯、载具、靶场与佣兵控件及恢复行为的验收，详见 [游戏操作 `DETAIL_SPEC`](re4r-gameplay-SPEC.md#验收)。

已在主线 `22300 / 47200` 从 UI 验证对白触发语音、脚步请求、环境音试听和停止，以及 BGM 状态和音量的手动恢复与热重载恢复。

冷启动主线实机验证 **Action voice** 在 **Ada**、**Ashley** 和 **Original** 间切换，核对出声、`PlayingId` 与 `MediaId` 变化、全局搜索 `voice` 以及热重载自动还原。API、映射和探针见[动作语音 `RESEARCH`](action-voice-RESEARCH.md)。

## Native debugging and UI inspection

**Verified in RE4R.** CDB `10.0.26100.9457` read modules, thread stacks and registers with `-pv`. A regular attach followed by `qd` preserved the same game process. After both checks, the game window responded and the Trainer returned `ready` and a fresh gameplay snapshot from the same Core generation.

ProcDump `12.02` captured live `-mt` and `-mm` dumps in chapter `23300`, stage `51201`. The game kept the same PID and the Trainer still returned `ready` with Core generation `3`. CDB and LLDB both opened the `-mm` dump offline and read stacks, registers and frames in `re4.exe` and the generation-specific Core DLL. ProcDump returned exit code `1` after reporting `Dump count reached`, so verify the completion message and open the dump to confirm capture.

当时的研究机器也提供 WinDbg Classic，可图形化查看同一转储。隔离异常测试验证了崩溃报告的持久化及跨进程读取。无界面 egui 测试和命名管道集成测试覆盖界面检查接口，待补的游戏内场景见[`ROADMAP`](rustic-trainer-ROADMAP.md#待扩展的实机验证)。
