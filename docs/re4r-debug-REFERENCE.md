# Rustic Trainer debug `REFERENCE`

Use this index to locate source code, SDK exports and existing implementations. For commands and probe examples, see [debug `TOOLING`](re4r-debug-TOOLING.md).

## Source and SDK references

| Location                                                                                                                                       | What to look up                                                                                                                            |
| ---------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| [lib.rs](../src/lib.rs), [loader.rs](../src/loader.rs), [reload_api.rs](../src/reload_api.rs), [core.rs](../src/core.rs)                       | Plugin exports, resident loader, reload contract, frame callbacks and game snapshots                                                       |
| [abi.rs](../src/abi.rs), [API.h](../vendor/reframework/API.h), [build.rs](../build.rs)                                                         | TDB lookup, typed calls, hooks, value types and generated REFramework bindings                                                             |
| [debug/](../src/debug), [Lua autorun](../lua/rustic_trainer_debug.lua), [CLI](../scripts/re4r-debug.ts)                                    | Debug pipe, job protocol, logs and traces, crash reports, memory, timings and UI inspection                                                |
| [game/](../src/game), [pack/](../src/pack), [items.rs](../src/items.rs), [terrain.rs](../src/terrain.rs), [sound/](../src/sound)               | Game features, character spawning and control, outfits and motion, runtime mod packs, collision, cameras, lighting and native sound events |
| [ui/](../src/ui), [input.rs](../src/input.rs), [dx12.rs](../src/dx12.rs), [screenshot.rs](../src/screenshot.rs), [config.rs](../src/config.rs) | Trainer widgets, custom overlays, focus and hotkeys, renderer, capture and persisted settings                                              |
| [Lua references](../lua/reference), [packager](../scripts/package-rustic-trainer.ts), [CLI tests](../tests/re4r-debug.test.ts)       | Runnable game probes, archive contents and command behavior                                                                                |

### SDK 与本地检出

Use [SDK export tools](re4r-debug-TOOLING.md#sdk-exports) for the running game build and local REFramework / SDK checkouts when comparing native signatures.

编写新功能时优先用 `rg` / `fd` 检索以下本地资产；需要最新上游信息时再按仓库规范查询。`temp/` 内容可能已清理，使用前先确认存在。

1. **RE4R 完整 TDB / IL2CPP Dump（含所有方法名、参数类型、返回值、字段偏移）**：
   - `temp/il2cpp_dump.json`（約 979MB，使用 `rg -n -A 120 '"chainsaw\.ClassName"\s*:' temp/il2cpp_dump.json` 检索，勿用 `read_file` 直接打开）
   - `temp/sdk_ida/chainsaw/`、`temp/sdk_ida/via/`、`temp/sdk_ida/share/`（C++ 结构体头文件，可直接 `read_file` 查看字段偏移与继承关系）
   - `temp/Enums_Internal.hpp`（所有枚举定义与数值）
2. **本地参考仓库缓存（`repository/installed/`）**：
   - `repository/installed/github.com/praydog/REFramework`（REFramework C++ 源码，含 `FreeCam.cpp` 等参考）
   - `repository/installed/github.com/biorand/re4r`（敌人、武器、服装及关卡生成数据，优先查看 `data/enemies.json`）
   - `repository/installed/github.com/GreenComfyTea/RE4-Health-Bars`（RE4R 敌人上下文、部位生命值和血条绘制）
   - `repository/installed/github.com/Keelhauled/re4r-scripts`（RE4R 的 REFramework Lua 调用示例）
   - `repository/installed/github.com/ccd775/GameModdingKnowledge`（RE4R 的 RSZ、PFB、角色替换和实机复核记录）
   - `repository/installed/github.com/alphazolam/EMV-Engine`（模型资源表、对象控制和 Lua 生成工具）
   - `repository/installed/github.com/NSACloud/RE-Asset-Library`（PAK 资产浏览、文件路径表及导出流程）
   - `repository/installed/github.com/NSACloud/RE-Mesh-Editor`（RE Engine 网格和材质格式及 Blender 导入导出）
   - `repository/installed/github.com/LiterallyMetaphorical/RE4R-AP-Wizard`（`assets/Lua/ArchipelagoRE4R/` 与 `assets/Data/` 含道具注入、拾取点数据、世界标记、打字机传送及佣兵模式 Lua 实现）

For an example of reading the current preset, listing outfits and checking an SDK write, see the [outfit Lua reference](../lua/reference/player-outfit.lua).

### Feature source entry points

- For character creation, targeting and cleanup, look up the [enemy catalog](../src/game/enemy_spawn_catalog.rs) and [spawn flow](../src/game/character_spawn.rs). For control transfer and outfit presets, look up [player control](../src/game/player_control.rs) and [costumes](../src/game/costume.rs).
- Input and focus start in [input.rs](../src/input.rs), [game/mod.rs](../src/game/mod.rs) and [world.rs](../src/game/world.rs). For position, facing and mesh parts, see [player.rs](../src/game/player.rs), [enemies.rs](../src/game/enemies.rs) and [mesh_parts.rs](../src/game/mesh_parts.rs).
- For font discovery, feature search, lighting and rendering, see [fonts.rs](../src/ui/fonts.rs), [overlay UI](../src/ui/mod.rs), [lighting.rs](../src/game/lighting.rs) and [dx12.rs](../src/dx12.rs). Terrain collision sampling lives in [terrain.rs](../src/terrain.rs).

## Logs and settings

Paths are relative to the game installation directory.

| Path                                             | What to look up                                                                                                             |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `re2_framework_log.txt`                          | Loader, SDK lookups, hook and renderer messages, including `LightDump` and `Back buffer format` entries when present        |
| `re2_fw_config.txt`                              | REFramework settings, including its camera override                                                                         |
| `reframework/data/rustic-trainer/config.json` | Saved Trainer settings                                                                                                      |
| `reframework/data/rustic-trainer/`            | Trainer data and debugger files. Read `status.crash_report_path` or the command's `trace_path` for the exact evidence file. |
