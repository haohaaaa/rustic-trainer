**简体中文** | [English](README.md)

# Rustic Trainer

面向 **Resident Evil 4 Remake（生化危机 4 重制版）** 的游戏内修改器与运行时 Mod 资源包管理器（Windows x64，基于 REFramework + DirectX 12）。

## 界面预览

### 功能实机展示

| 运行时换装与跨包混搭 | 单独装备可复用部件（无需重启游戏） |
| :---: | :---: |
| <img src="docs/assets/costume/image.png" alt="运行时换装与跨包混搭" width="420"> | <img src="docs/assets/costume/runtime-pack.png" alt="运行时单独装备可复用部件" width="420"> |

| 接管当前队友控制权 | 自由混搭骨骼、动作库与语音 | 动作与表情播放器 |
| :---: | :---: | :---: |
| <img src="docs/assets/partner-control/control-ashley.png" alt="接管当前队友控制权" width="280"> | <img src="docs/assets/partner-control/image.png" alt="自由混搭骨骼、动作库与语音" width="280"> | <img src="docs/assets/motion/kick-them.png" alt="动作与表情播放器" width="280"> |

| 地形支撑与碰撞可视化 | 攀爬场景外山体与路径点 | 湖岸探索与沉船区域 |
| :---: | :---: | :---: |
| <img src="docs/assets/terrain-support/terrain-and-visualization.png" alt="地形支撑与碰撞可视化" width="280"> | <img src="docs/assets/terrain-support/lago-mountain.png" alt="地形支撑爬山与路径点" width="280"> | <img src="docs/assets/terrain-support/lago-bank.png" alt="湖岸探索" width="280"> |

### 主题与标签页

| 浅色主题（Light） | 深色主题（Dark） |
| :---: | :---: |
| <img src="docs/assets/light-all.png" alt="Rustic Trainer 浅色主题" width="420"> | <img src="docs/assets/dark-all.png" alt="Rustic Trainer 深色主题" width="420"> |

| 资源包库与角色切换 | 套装预览与可复用部件 | 全局资源替换（Resource mods） |
| :---: | :---: | :---: |
| <img src="docs/assets/dark-packs-library.png" alt="资源包库" width="280"> | <img src="docs/assets/dark-packs-outfit-detail.png" alt="套装与部件详情" width="280"> | <img src="docs/assets/dark-packs-resources.png" alt="全局资源替换" width="280"> |

| Player | Weapon | Inventory | World |
| :---: | :---: | :---: | :---: |
| <img src="docs/assets/dark-player.png" alt="Player" width="210"> | <img src="docs/assets/dark-weapon.png" alt="Weapon" width="210"> | <img src="docs/assets/dark-inventory.png" alt="Inventory" width="210"> | <img src="docs/assets/dark-world.png" alt="World" width="210"> |

| Stats | Misc | Settings |
| :---: | :---: | :---: |
| <img src="docs/assets/dark-stats.png" alt="Stats" width="280"> | <img src="docs/assets/dark-misc.png" alt="Misc" width="280"> | <img src="docs/assets/dark-settings.png" alt="Settings" width="280"> |

## 安装方法

1. 为《生化危机 4 重制版》安装 **REFramework**。
2. 前往 [GitHub Releases](https://github.com/haohaaaa/rustic-trainer/releases/latest) 下载最新的 `Rustic-Trainer-*.zip`。
3. 在游戏关闭状态下，使用 **Fluffy Mod Manager** 安装该 `.zip` 压缩包（或将压缩包内的 `reframework` 目录直接解压到游戏根目录）。
4. 启动游戏后按 **F2** 打开或聚焦 Trainer 窗口。按一次 **Esc** 切换为半透明待机模式，连按两次 **Esc** 隐藏窗口。

## 主要功能

- **玩家与队友（Player & Partner）**：无敌、生命值锁定、移动/动作倍率、体型缩放、传送、路径点管理以及角色姿态/动作冻结控制。
- **武器与背包（Weapon & Inventory）**：弹药、武器手感/射速、防弹衣与匕首耐久、物品与货币编辑、添加物品。
- **世界与镜头（World & Camera）**：游戏速度、敌人控制、自由视角（FreeCam）、光照与色调映射、流程进度以及佣兵模式辅助。
- **统计与迷你 HUD（Stats & Mini-HUD）**：实时 FPS / 帧时间、动态难度（DA / Rank）、DPS、2D 雷达、移动轨迹以及可选的置顶迷你 HUD。
- **界面与个性化（Display & Customization）**：支持 13 种界面语言（English、简体中文、繁體中文、日本語、한국어、Español、Français、Deutsch、Italiano、Português、Polski、Русский、Tiếng Việt，首次启动自动匹配 Windows 语言）、浅色/深色主题、界面与虚拟光标缩放、自定义字体、待机透明度、模糊/容错搜索（支持拼音与罗马音等拉丁字母关键词），以及 **Settings** 中的快捷键自定义。

## 运行时 Mod 资源包（Packs）

1. 打开 **Packs → Library settings**，选择存放资源包文件夹或 `.zip` 的目录，点击 **Apply & Scan**。
2. **Outfits**：选择 **Player** 或 **Partner**，点击 **Equip outfit**（服装补丁点击 **Apply to current outfit**），并在下方调整选项与预设。
3. **混搭与部件编辑**：跨包混搭 **Reusable parts** 中的可复用部件、预览效果，或直接点击图标应用/撤销替换并保存、导入/导出搭配预设。
4. **Resource mods**：独立启用或禁用全局资源替换包。

> **提示**：如果 Fluffy Mod Manager 已经针对同一游戏路径安装了其他替换 Mod，请在启用对应的运行时 Pack 前先在 Fluffy 中禁用该条目。

## 制作 Mod 资源包

将现有《生化危机 4 重制版》Mod（文件夹或压缩包）转换为 Pack **无需手写 JSON**，最简单的方式是使用内置的 **AI 一键转包**：

1. 在游戏内打开 **Packs** 标签页，点击 **Copy AI pack prompt**（复制 AI 转包提示词）。
2. 将提示词直接发给你的 AI 编程助手并告知现有 Mod 所在路径，AI 会自动阅读随包附带的制作规范与模板，在你的包库目录中生成 Pack 并调用 `re4r-pack.exe` 完成校验。

> **设计哲学（传统 Mod vs. Pack）**：传统 Fluffy Mod 往往把全身/发型/服装打包成整包替换，而 Rustic Pack 主打**运行时跨包混搭**（`outfit`、可复用 `parts`、`options` 与 `resource`）。结构清晰的 Mod 可直接按文件/清单转换；若原 Fluffy Mod 是整块合并的单体模型，则建议先用 **Blender**（配合 RE Mesh Editor）按头、发、服装、配件拆分为独立部件网格再打包。

如需手动制作或深入定制，GitHub 完整发布包已在 `reframework/data/rustic-trainer/pack-authoring/` 目录内附带 `re4r-pack.exe`、示例模板与制作指南*（Nexus Mods 版因平台上传限制不含 `.exe` 辅助程序；在 Nexus 版中可直接粘贴 Pack 路径，如需 `re4r-pack.exe` 或图形化路径选择器请从 [GitHub Releases](https://github.com/haohaaaa/rustic-trainer/releases/latest) 下载完整包）*：

- [Pack 制作流程](docs/pack-authoring-WORKFLOW.md)
- [Pack 作者 CLI 说明](docs/pack-authoring-cli-SPEC.md)
- Pack 制作 Skill（[English](skills/re4r-pack-authoring/SKILL.md) · [简体中文](skills/re4r-pack-authoring/references/zh-CN.md)）

## 第三方开源声明（Third-Party Notices）

本分发包包含或静态链接了以下第三方开源组件：

- **REFramework** 插件 SDK 头文件（`API.h`）— MIT License
- **egui**、**egui_extras**、**egui_inspection**、**egui_plot** — MIT OR Apache-2.0
- **egui-phosphor**（及 Phosphor Icons）— MIT OR Apache-2.0
- **zip**、**ruzstd**、**glam**、**serde**、**serde_json**、**tempfile**、**log**、**windows-rs** — MIT OR Apache-2.0

---

如需从源码构建、热重载或参与开发，请参阅 [Developer Guide](docs/DEVELOPMENT.md) 与 [Module Specification](docs/rustic-trainer-SPEC.md)。
