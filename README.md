**English** | [简体中文](README.zh-CN.md)

# Rustic Trainer

An in-game trainer and runtime mod pack manager for **Resident Evil 4 Remake** (Windows x64, powered by REFramework + DirectX 12).

## Screenshots

### Feature Showcase

| Runtime Outfit & Part Mixing | Equip Reusable Parts Individually |
| :---: | :---: |
| <img src="docs/assets/costume/image.png" alt="Runtime Outfit and Part Mixing" width="420"> | <img src="docs/assets/costume/runtime-pack.png" alt="Equip Reusable Parts at Runtime" width="420"> |

| Control Active Partner | Mix Skeleton, Motion & Voice | Motion & Facial Player |
| :---: | :---: | :---: |
| <img src="docs/assets/partner-control/control-ashley.png" alt="Control Active Partner" width="280"> | <img src="docs/assets/partner-control/image.png" alt="Mix Skeleton Motion and Voice" width="280"> | <img src="docs/assets/motion/kick-them.png" alt="Motion and Facial Player" width="280"> |

| Terrain Support & Visualization | Climb Out-of-Bounds & Waypoints | Lakeside Exploration |
| :---: | :---: | :---: |
| <img src="docs/assets/terrain-support/terrain-and-visualization.png" alt="Terrain Support and Visualization" width="280"> | <img src="docs/assets/terrain-support/lago-mountain.png" alt="Climb Mountain with Terrain Support and Waypoints" width="280"> | <img src="docs/assets/terrain-support/lago-bank.png" alt="Lakeside Exploration with Terrain Support" width="280"> |

### UI Themes & Tabs

| Light Theme | Dark Theme |
| :---: | :---: |
| <img src="docs/assets/light-all.png" alt="Rustic Trainer Light Theme" width="420"> | <img src="docs/assets/dark-all.png" alt="Rustic Trainer Dark Theme" width="420"> |

| Pack Library | Outfit Detail & Reusable Parts | Resource Mods |
| :---: | :---: | :---: |
| <img src="docs/assets/dark-packs-library.png" alt="Pack Library" width="280"> | <img src="docs/assets/dark-packs-outfit-detail.png" alt="Outfit Detail & Reusable Parts" width="280"> | <img src="docs/assets/dark-packs-resources.png" alt="Resource Mods" width="280"> |

| Player | Weapon | Inventory | World |
| :---: | :---: | :---: | :---: |
| <img src="docs/assets/dark-player.png" alt="Player Tab" width="210"> | <img src="docs/assets/dark-weapon.png" alt="Weapon Tab" width="210"> | <img src="docs/assets/dark-inventory.png" alt="Inventory Tab" width="210"> | <img src="docs/assets/dark-world.png" alt="World Tab" width="210"> |

| Stats | Misc | Settings |
| :---: | :---: | :---: |
| <img src="docs/assets/dark-stats.png" alt="Stats Tab" width="280"> | <img src="docs/assets/dark-misc.png" alt="Misc Tab" width="280"> | <img src="docs/assets/dark-settings.png" alt="Settings Tab" width="280"> |

## Installation

1. Install **REFramework** for Resident Evil 4 Remake.
2. Download the latest `Rustic-Trainer-*.zip` from [GitHub Releases](https://github.com/haohaaaa/rustic-trainer/releases/latest).
3. While the game is closed, install the `.zip` via **Fluffy Mod Manager** (or extract its contents into the game folder).
4. Launch the game and press **F2** to open or focus the Trainer window. Press **Esc** once to switch to translucent standby mode, or twice to hide it.

## Key Features

- **Player & Partner**: God mode, health, movement/animation speed, size scaling, teleport, waypoints, and posing/freeze controls.
- **Weapon & Inventory**: Ammo, weapon feel/fire rate, vest/knife durability, item & currency editor, and item adder.
- **World & Camera**: Game speed, enemy controls, free camera, lighting/tone mapping, progression, and Mercenaries helpers.
- **Stats & Mini-HUD**: Live FPS / Frame Time, Dynamic Difficulty (DA / Rank), DPS, 2D Radar, movement trail, and an optional always-on-top Mini-HUD.
- **Display & Customization**: 13 UI languages (English, 简体中文, 繁體中文, 日本語, 한국어, Español, Français, Deutsch, Italiano, Português, Polski, Русский, Tiếng Việt — auto-detected from Windows on first launch), Light/Dark theme, UI & virtual cursor scaling, custom fonts, idle opacity, fuzzy/typo-tolerant search (with Latin-script keywords), and configurable hotkeys under **Settings**.

## Runtime Mod Packs

1. Open **Packs → Library settings**, select the folder containing your pack folders or `.zip` archives, and click **Apply & Scan**.
2. **Outfits**: Choose **Player** or **Partner**, click **Equip outfit** (or **Apply to current outfit** for outfit patches), and customize options below.
3. **Edit outfit parts**: Mix reusable parts from different packs, preview them, and save/import/export your own presets.
4. **Resource mods**: Enable or disable standalone asset replacement packs.

> **Tip**: If Fluffy Mod Manager already installed a replacement for the same game path, disable that Fluffy entry before enabling a runtime pack.

## Creating Mod Packs

The easiest way to convert an existing RE4 Remake mod folder or archive into a Pack is **AI-assisted conversion** — no manual JSON editing required:

1. Open the **Packs** tab in-game and click **Copy AI pack prompt** (or use the Pack authoring Skill below).
2. Paste the prompt into your AI coding assistant and point it to your existing mod folder or `.zip` — it will read the bundled authoring docs/templates, generate the Pack inside your library folder, and validate it with `re4r-pack.exe`.

> **Design philosophy (Mod vs. Pack)**: Unlike traditional Fluffy mods that bundle an entire body/hair/outfit into monolithic slot swaps, Rustic Packs are designed for **runtime mix-and-match** (`outfit`, reusable `parts`, `options`, and `resource`). Simple mods convert directly at the manifest/file level; monolithic character mods may need **Blender** (with RE Mesh Editor) to split merged meshes into independent reusable parts before packaging.

For manual authoring, the full GitHub release archive also includes `re4r-pack.exe`, example templates, and authoring guides under `reframework/data/rustic-trainer/pack-authoring/` *(the Nexus Mods archive omits `re4r-pack.exe` due to `.exe` upload rules — grab the full archive from [GitHub Releases](https://github.com/haohaaaa/rustic-trainer/releases/latest) if you need the standalone CLI)*:

- [Pack authoring workflow](docs/pack-authoring-WORKFLOW.md)
- [Pack authoring CLI](docs/pack-authoring-cli-SPEC.md)
- Pack authoring Skill ([English](skills/re4r-pack-authoring/SKILL.md) · [简体中文](skills/re4r-pack-authoring/references/zh-CN.md))

## Third-Party Notices

This distribution includes or statically links the following third-party open-source components:

- **REFramework** plugin SDK headers (`API.h`) — MIT License
- **egui**, **egui_extras**, **egui_inspection**, **egui_plot** — MIT OR Apache-2.0
- **egui-phosphor** (and Phosphor Icons) — MIT OR Apache-2.0
- **zip**, **ruzstd**, **glam**, **serde**, **serde_json**, **tempfile**, **log**, **windows-rs** — MIT OR Apache-2.0

---

Looking to build from source, hot-reload, or contribute? See the [Developer Guide](docs/DEVELOPMENT.md) and [Module Specification](docs/rustic-trainer-SPEC.md).
