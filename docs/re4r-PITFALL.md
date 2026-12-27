# Rustic Trainer `PITFALL`

这些条目整理自原开发笔记。原记录未标明逐项验证日期或游戏构建，复现前应核对当前游戏、REFramework 和依赖版本。行为契约见 [Trainer `MODULE_SPEC`](rustic-trainer-SPEC.md)。源码入口见[调试 `REFERENCE`](re4r-debug-REFERENCE.md)。

上传 Trainer 到 Nexus Mods 时，查阅 [Nexus Mods 发布 `PITFALL`](nexus-release-PITFALL.md)中的 `.exe` 限制与上传包选择。

## 输入穿透、双光标和暂停菜单

- **输入穿透**：屏蔽 Win32 消息后，游戏仍可能通过托管 HID 或 GUI 接口读取输入。RE Engine 同时使用 `WM_INPUT` 和托管层的键鼠、指令与 GUI 查询。
- `input.rs` 必须同时拦截 `WM_INPUT` 的 `RIM_TYPEKEYBOARD` 与 `RIM_TYPEMOUSE`（`usButtonFlags`），并用 `swallowing_escape` / `swallowing_mouse_click` 锁存完整按下➔抬起+`160ms` 周期；
- `lib.rs` 在 `on_message` 与 `on_present` 中同步调用 `game::set_block_game_input(block_kb, block_esc, block_mouse)`，由 `game.rs` 的 PostHook 将对应托管查询返回值清零。
- RE4R 即使在主菜单也会调用 `ShowCursor(FALSE)` 隐藏 Win32 硬件光标，因此**不能用 `GetCursorInfo` 判断游戏是否处于菜单光标模式**；也不能用“距离屏幕中心 `> 6px`”的启发式判断（3D 游戏中单帧快速甩鼠标会在游戏 `SetCursorPos(center)` 前触发偏移，导致光标被反复吸回屏幕中心）。
- **正确做法（`src/game/mod.rs` 的 `snapshot.game_cursor_active`）**：仅综合 `chainsaw.GuiManager::get_GuiOpenCloseData()::get_CurrActiveInputevel() > 0`（注意 TDB 原生拼写漏了 `L`，即 `get_CurrActiveInputevel`）、`chainsaw.GuiManager::isMousePointerDispGui(0, 0)` 或 `snapshot.phase != Phase::Ready`。**不要**把 `operation_enabled == false` 并入 `game_cursor_active`（实机在正常跑图或 Trainer 接管输入时也会为 `false`，会同时导致光标锁回屏幕中心并隐藏 ESP）。当处于菜单/背包光标模式时使用 `WM_MOUSEMOVE` + `GetClientRect` 缩放（与游戏光标重合，不要额外隐藏 `draw_virtual_cursor`）；当处于 3D 游戏时忽略 `WM_MOUSEMOVE`、仅累加 `WM_INPUT` 相对位移。
- **背包界面双光标错位与 `GuiType::MouseCursor` 常驻陷阱（2026-12-27 实机复现）**：背包（`ITEMS`）打开时 `get_CurrActiveInputevel()` 仍为 `0`、`PlayerHeadUpdater::get_OperationEnabled()` 也可能为 `true`，导致仅靠这两项会忽略 `WM_MOUSEMOVE`、改用原始 `WM_INPUT` 增量而与游戏软光标错位。同时**不能**改用 `isOpenGui(19, 0)`（`chainsaw.GuiType::MouseCursor`）：实机验证它在正常跑图时也常驻 `true`，会导致 `uses_os_cursor` 误开、光标跟着游戏锁鼠标回屏幕中心。应改用 `chainsaw.GuiManager::isMousePointerDispGui(chainsaw.RenderOutputType, via.hid.GamePadButton)`（参数 `0, 0`）：背包打开为 `true`，正常跑图为 `false`（已绑定于 `src/game/world.rs::gui_is_mouse_pointer_disp`，`gen 23` 热重载验证）。
- 暂停菜单检测字段名为 `<ActiveGuiTypeBit_0>k__BackingField`（无前导下划线），bits `53 | 54` 对应 `InGameMenu` / `InGameMenuBackground`。

- **Pack 选择器**（2026-12-04）。用户在游戏中打开进程内选择器后，弹窗已显示，鼠标仍留在游戏中。选择器改用独立进程，启动时交接鼠标捕获和前台窗口。用户复测确认可以用鼠标操作独立 ZIP 选择器。[定点校验](rustic-trainer-SPEC.md#运行时-mod-包)
- **窗口外缘缩放热区点击穿透（egui 0.38，2026-12-09 实机复现）**：`egui` 的侧边缩放命中区会按 `resize_grab_radius_side (3pt) + interact_radius (5pt) = 8pt` 向窗口外延伸（四角更大）。若 `input.rs::is_pointer_over_overlay` 的 `RESIZE_GRAB_MARGIN_PT` 小于该范围（如 `5.0pt`），在窗口外 `5~8pt` 区域虽已切出缩放光标但点击仍会穿透到背景并退出聚焦。需保持 `RESIZE_GRAB_MARGIN_PT >= 10.0`，并在 `mod.rs` 将缩放光标纳入 `wants_pointer`。

## 传送、位置冻结与转向被覆盖

- 传送角色必须同时写 `CharacterContext::set_Position`、`BodyGameObject -> via.Transform::set_Position`，并调用 `via.physics.CharacterController::warp()`，否则物理胶囊体会把角色拉回原位。
- 冻结位置（玩家 `freeze_position` 或敌人 `freeze_enemies`）必须在冻结期间调用 `via.physics.CharacterController::set_Enabled(false)`，解除冻结时恢复 `set_Enabled(true)` 并调用 `warp()`。
- 非冻结状态下改角色朝向必须调用 `CharacterBodyUpdater::warp(pos, rot)`（vtable 86）+ `CharacterContext::set_Rotation(rot)`，否则动作系统下一帧会覆盖 `Transform::set_Rotation`。

## 布局、图形填充与滑条抖动

- **功能卡片右侧裁切（egui 0.38，2026-12-08 离线复现）**。滑条内部把轨道和可编辑数值框放进同一行。即使外层使用 `horizontal_wrapped`，这组控件也可能超出列宽并撑宽后续行。把放不下的滑条组移到下一行，长列表条目用可换行的布局，填满行宽的滑条按字号给数值框预留空间。功能卡片按列宽分配，外层提供纵向滚动。[布局验证记录](overlay-debug-VERIFICATION.md#功能卡片布局)
- `ui.add_enabled_ui(...)` 在横排中会分配子 `Ui`，用掉当前行的剩余宽度。用 `ui.add_enabled(enabled, Widget)` 禁用单个控件。需要分组禁用的控件可另起一行。
- 折线图下方半透明填充严禁使用 `PathShape::convex_polygon`（非凸波形会产生斜向三角扇伪影），必须逐段构造垂直梯形条 `egui::Mesh`。
- `egui` 默认拉丁字体不含 `● / ━ / ◆` 等几何符号，图例应直接用 `Painter` 绘制矢量形状；`egui::Id::new` 已弃用，统一使用 `egui::Id::unique`。
- **严禁在 `horizontal_wrapped` 中把变宽实时数字（如 `0°` / `-1°` / `-120°`）放在 `egui::Slider` 左侧**：宽度跳变会拖动滑条位置导致鼠标相对滑条每帧来回偏移，引发 60fps 自激振荡（数值原地狂抖）。
- **严禁在每帧同步回写 `live_deg` 到 `.step_by(1.0)` 的 `Slider` 时仅凭 `slider_resp.changed()` 写回游戏朝向**：`step_by` 被动取整会在无交互帧触发 `changed() == true`，锁死角色朝向；必须同时要求显式用户交互（`clicked || dragged || drag_stopped || has_focus || lost_focus`），并在同步回写时先 `.round()`。
- **自适应网格与左边框缩放留白（egui 0.38，2026-12-09 实机复现）**：
  - 在 `Frame` 内把不换行卡片放进 `ui.horizontal_wrapped` 会把整行最小宽度锁进 `Window`（展开后无法拖窄窗口）；若改用瀑布流 `masonry::show_keyed`，选中态（`1.5px` 边框）与未选中态（`1.0px` 边框）相差 `1px` 也会把后续卡片挤到最右列。需要按行从左到右排列的均等卡片应使用 `masonry::show_grid_keyed`，并在每张卡内用 `right_to_left` 图标 + `Label::truncate()` 保证单行不换行。
  - `Window` 内嵌套 `ScrollArea::vertical()` 时，只要滚动区内任一未换行元素比当前拖窄后的宽度宽，`ScrollArea` 就会把 `last_content_size.x` 顶回原宽度，导致按住左边框拖窄且未松手时内容缩进去了、外框却留在原宽而在右侧留白（松手才恢复）。`Packs` 主滚动区改用 `ScrollArea::both().auto_shrink([false, false])` 避免把子元素最小宽度回传给 `Window`。
- **透明/无边框 `Button` 在 `hovered` 态发生 `2px` 宽度跳动（egui 0.38，2026-12-09 实机复现）**：`egui` 的 `Button::atom_ui` 会按 `visuals.widgets.{inactive,hovered}` 的 `bg_stroke.width` 扣减内边距，但调用方的 `.stroke(Stroke::NONE)` 是在样式计算之后覆盖描边。若 `inactive.bg_stroke` 为 `Stroke::NONE`（`0px`）而 `hovered.bg_stroke` 为 `1.0px`，悬停到使用 `.stroke(Stroke::NONE)` 的激活标签时整枚按钮会窄 `2px`、牵动后续控件左移。需保持 `inactive`/`hovered`/`active` 与激活覆盖的 `bg_stroke.width` 一致（例如无边框时改用 `Stroke::new(1.0, Color32::TRANSPARENT)`，激活态用同色 `1.0px` 描边）。

## 镜头和灯光覆盖被游戏回写

- `FreeCam`、`PlayerLightController` 与 `ToneMapping` 都会在 `LateUpdateBehavior` 被游戏脚本覆写，必须在 `on_post_application_entry("LateUpdateBehavior")` 与 `on_pre_application_entry("BeginRendering")` 中重刷。
- 真实手电筒是 `chainsaw.Flashlight` 子树下的 3 个 `via.render.IESLight`（不继承自 `SpotLight`，需单独调用 `IESLight` 方法）；玩家背光来自非手电筒的 `chainsaw.PlayerLightController`。
- `via.render.ToneMapping` 的暗角方法在 RE4R TDB 中为无下划线的 `setVignetting`（`Disable = 2`）及 `set_VignettingBrightness`；曝光、对比度、暗角开关、暗角亮度**必须独立追踪基线**，绝不可在未开启 `Manual EV` 时回写 `orig_ev` 锁死自动曝光。
- 暗角与镜头覆盖异常时，检查游戏目录的 `re2_fw_config.txt`。历史复现中，REFramework 的 `Camera_Enabled=true` 会与 Trainer 争写 `VignettingBrightness`。

## HDR 切换后界面缺字、底色发灰或 GPU 等待卡死

- 每次 `Dx12Renderer` 重建（`on_device_reset`、SwapChain 指针/格式/尺寸变化或渲染失败）都必须通过 `Overlay::reset_renderer()` 同步重建 `egui::Context`，否则 `textures_delta` 为空导致字体贴图缺失、窗口彻底消失。
- RE4R 的 SDR 与 HDR10 都可能使用 `DXGI_FORMAT_R10G10B10A2_UNORM`。在游戏更新线程读取 `via.render.Renderer.get_HDRMode()` 判断游戏的原生 HDR 状态，而不是从 DXGI 格式、显示器能力或磁盘配置推断。第一次读到之前沿用 SDR，临时读不到时保留上次值。仅 HDR 状态变化时更新着色器常量，不重建 egui 或 GPU 资源。
- 10 位 SDR 沿用 sRGB 直出；启用游戏 HDR 的 10 位输出将叠加层转换为 Rec.2020 / ST.2084 PQ，UI 白点与 scRGB 路径同为 200 nit。直接在 PQ 后缓冲上绘制时，半透明像素仍在编码空间混合，并非线性光合成。转换只作用于 Rust Trainer 叠加层，不修改游戏 HDR 或 REFramework 自带界面。
- `wait_for_fence` 需判断 `u64::MAX`（Device Removed）并设置有限超时避免挂死。

## 模型部件与地形射线

- 玩家外观可能分布在多个 `via.render.Mesh`。遍历 `BodyGameObject` 的 `Transform` 子树，并跳过挂有 `chainsaw.Arms` 的武器分支。用 `getPartsEnableIndicesCount` 和 `getPartsEnableIndices` 枚举有效部件。当前服装实测不少网格只有部件 `0`，`getPartsEnableCount` 返回的是标志位容量 `256`。材质名用于标识网格，单个部件保留实际 ID。
- 梯子、跳下和过场动作期间，游戏会接管角色状态。修改穿墙或落点时保留动作期间的暂停与恢复路径。行为条件见 [Trainer `MODULE_SPEC`](rustic-trainer-SPEC.md#地形支撑与画面落点)，既有验收见[地形实测](gameplay-VERIFICATION.md#地形支撑与探索)。
- 地形射线使用静态重载 `via.physics.System::castRay(CastRayQuery, CastRayResult) -> System.Void`。由调用方创建结果对象，查询使用 `chainsaw.CollisionUtil.Filter.TerrainAll`，并按距离排序。读取 `getContactPoint(0)` 返回的未装箱 `ContactPoint.Position`（偏移 `0x0`，三个 `f32`）。单参数重载返回的指针在本机实测无法作为托管对象读取。
- 屏幕鼠标转世界射线使用 `invert_mat4(&view_proj)` 在 `ndc_z = 0.5` 反投影后取 `normalize(p_mid - cam_pos)`，兼容标准 Z 与 Reverse-Z 投影矩阵。`Pick on screen` 激活且鼠标在主窗口外时置 `gizmo_hovered = true`，复用 `InputBridge` 拦截游戏点击，避免误开枪。
- 地形支撑排查应分开核对渲染表面、实际碰撞和临时物体的清理。使用[地形射线探针](re4r-debug-TOOLING.md#terrain-raycast-probe)，已有结果见[地形实测](gameplay-VERIFICATION.md#地形支撑与探索)。
