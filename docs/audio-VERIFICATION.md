# 音频验证记录

[返回验证索引](runtime-verification-VERIFICATION.md)

## 试听与动作语音

已在主线 `22300 / 47200` 从 UI 验证对白触发语音、脚步请求、环境音试听和停止，以及 BGM 状态和音量的手动恢复与热重载恢复。

冷启动主线实机验证 **Action voice** 在 **Ada**、**Ashley** 和 **Original** 间切换，核对出声、`PlayingId` 与 `MediaId` 变化、全局搜索 `voice` 以及热重载自动还原。API、映射和探针见[动作语音 `RESEARCH`](action-voice-RESEARCH.md)。

## 人物语音复验

1. 记录当前角色配置。在已进入主线且对白空闲时，以游戏全局英文语音建立基线。临时设 Leon 为简体中文、Ashley 为日语、Luis 为俄语、Ada 为 **Follow game**。
2. 运行 `pnpm --silent debug lua --file lua/reference/character-voice-language.lua`。默认请求章节 `23100` 索引 `2`，依次实听 Ashley 日语和 Leon 简中。把 Ashley 切到 **Follow game** 后重播，确认 Ashley 为英文、Leon 仍为简中，再恢复 Ashley 日语。探针的 `radio` 和 `event` 模式用同一句剧情 GUID 生成不同消息句柄。原生通讯和完整过场的验证各自需要播放原生场景。
3. 用下方探针重播 `csa411` 通讯，实听 Leon 简中和 Luis 俄语。将 Leon 切到 **Follow game** 后复播，实听 Leon 英文和 Luis 俄语。恢复 Leon 简中后，按 **Save config** 保存并执行 `pnpm dev`。用 `pnpm --silent debug status` 核对同一 PID、新 Core 已就绪、`reload.previous_unloaded=true`，再复播通讯验证两种语言均能出声。
4. 关闭最后一个使用某语言的角色覆盖后，用日志核对该语言银行的卸载情况。结束后恢复原有角色配置和游戏全局语音语言，按 **Save config** 保存。

`csa411` 在已验证游戏版本的原生通讯目录中为影片 `12`。在通讯空闲时先运行 `load`，再把 `mode` 改为 `play` 执行。如果加载尚未完成，稍后重试 `play`。每次重播结束后只为本次预览执行 `stop`，返回 `created=false` 时可开始下一轮。该探针需要当前主线场景已加载通讯资源。

```powershell
@'
local mode = "load" -- load, play, stop
local movie = 12
local resources = assert(sdk.get_managed_singleton("chainsaw.GuiResourceManager"))
local movies = assert(resources:get_field("_RadioMsgMovie"))

if mode == "load" or mode == "play" then
    local messages = assert(sdk.get_managed_singleton("chainsaw.MessageManager"))
    local radio = assert(messages:call("get_RadioMsgManager"))
    assert(not radio:call("get_IsActiveRadioMsg"), "Wait for current radio")
end

if mode == "load" then
    assert(movies:call("isExistMovieAsset", movie), "Movie unavailable")
    assert(not movies:call("isCreatedMovieAsset", movie), "Movie already in use")
    movies:call("createMovie", movie, nil)
elseif mode == "play" then
    local ready = movies:call("isReadyMovie", movie)
    assert(ready and ready:call("GetValueOrDefault"), "Movie not ready")
    movies:call("playMovie", movie)
else
    assert(mode == "stop", "Unknown mode")
    if movies:call("isCreatedMovieAsset", movie) then
        movies:call("stopMovie", movie)
        movies:call("deleteMovie", movie)
    end
end
return { movie = movie, created = movies:call("isCreatedMovieAsset", movie) }
'@ | pnpm --silent debug eval -
```

排查时运行 `pnpm --silent debug logs 120 --reframework --grep DialogueVoice`。将角色实际听到的语言和对应的日志一起记录。

| 现象 | 复核方式 |
| --- | --- |
| 目标语言未加载或出现 `hook unavailable` | 查当前 Core 代际、常驻与场景 hook 状态、语言银行加载结果。游戏更新后，用[本地 PAK 查询](character-voice-language-RESEARCH.md#本地-pak-查询)核对路径、语言后缀和 Wwise 版本。 |
| 常驻对白已替换，通讯或过场仍为英文 | 复播原生影片或场景，查原始 Wwise `EventId` 对应的角色轨和目标语言条目。单个 `TriggerId` 可以对应多条场景轨。 |
| 事件已重映射且 Wwise 返回 `PlayingId`，实听无声 | 先对同一角色做 **Follow game** 对照，再检查完整 WEM 和父级 Actor-Mixer 输出总线。`csa411` 的 Leon 曾在此处回归。 |

复验记录写明日期、游戏版本、Core 代际、章节或场景、角色设置、可取得的原始与合成 `EventId`，以及每条轨的实听结果。游戏更新后将银行与事件数量用于对照，是否通过以出声和语言为准。

## 人物语音实测记录

**人物语音语言（2026-12-27）**。PID `34820`，英文语音，章节 `23100`，场景 `50100`。`pnpm dev` 从 Core `gen 6` 热重载到 `gen 7`，上一代已卸载。`gen 8` 从 **Character voice languages** 选择语言并用[对白探针](../lua/reference/character-voice-language.lua)请求台词。玩家先听到简中 Leon 和日语 Ashley，再确认 Ashley 改回 **Follow game** 后为英文。同一个 Leon 请求把 `2802250425` 路由到 `2136146690`，Ashley 跟随游戏时保留 `307832694`。两句在 `_ReqIdContainerDict` 中分别对应 `KindID` `100000` 和 `200030`。

- `gen 8` 用 `requestRadioConv` 包装普通对白，返回 `RadioConvMessageParamHandle`，同一次请求的两句分别路由到 Ashley 日语和 Leon 简中。原生通讯影片的验证见下方 `gen 11` 记录。
- `gen 9` 加载手动存档槽 `6` 后，从场景 `50100` 进入 `50201`。再次请求普通对白和 `EventMessageParamHandle`，两条路径都保留 Ashley 的原始事件并将 Leon 路由到简中。事件对白探针覆盖了过场使用的消息类型，完整原生过场仍待复核。
- `gen 9` 将 Leon 切回 **Follow game** 后，两份简中银行的卸载结果均为 `AK_Success`（`[1, 1]`）。重新选择简体中文时，两份银行再次加载成功。
- Leon 简中开启时再次执行 `pnpm dev`。同一 PID 从 `gen 9` 进入 `gen 10`，`previous_unloaded=true`，REFramework 日志再次记录简中银行卸载 `[1, 1]`。新 Core 按原有配置启动，四个角色均为 **Follow game**。
- `pnpm dev` 在同一 PID 热重载至 `gen 11`。英文游戏下，简中、日语和俄语各加载 1,190 个常驻事件和 139 个场景事件。用原生影片加载器播放 `csa413` 通讯，Leon 的 `954860212` 路由至简中，Luis 的 `318091127` 路由至俄语，玩家实听确认两种语言。
- 用本地场景音频请求试听 Ashley 的 `csa143` 短喊和 `csa039` 对白。`csa039` 的事件 `3942177525` 路由到日语 `550174721`，Wwise 分配 `PlayingId=97758`，玩家确认是日语。该试听验证了过场对白轨的播放，未重演完整 `csa039` 过场。
- `gen 12` 播放原生通讯 `csa411` 时，Leon 的简中请求取得 `PlayingId`，但实听只有 Luis 的俄语。将 Leon 临时切到 **Follow game** 后，实听为 Leon 英语和 Luis 俄语。恢复简中并修复父级输出总线继承后，`pnpm dev` 热重载至 `gen 13`，同一段重播实听为 Leon 简中和 Luis 俄语。
- `gen 18 / 19`（2026-12-27，主线 `23300 / 51201`，PID `34820`）：定位到按 `Ctrl` 切换靠近/分散队形时，`ch_cha1.sbnk` 的 `Event 3052338289`（`Trigger 3316155454 / 3998265554`）实际是 `ch_cha1_media.sbnk` 中的无语言衣物/装备音效；真正的回应人声走 `ch_cha1_voice_emo.sbnk`（Ashley，193 条完整流式 WEM，如 `3869448728 / 3637939442`、`3246809536 / 3070323765`）与 `ch_cha0_voice_emo.sbnk`（Leon，206 条完整流式 WEM）。在 [dialogue_voice.rs](../src/game/dialogue_voice.rs) 将两库纳入 `CHARACTER_BANK_SPECS`（独立 ID 段 `character_bank_id_base`，按 `SoundCharacterContainer._CharaContext.get_KindID()` 与原始 `EventId` 匹配，保留 **Follow game** 回退）后，简中加载 `96` 银行、`1190` 常驻对话、`139` 场景事件与 `399` 角色事件。`gen 18` 实听确认 Ashley `Ctrl` 日语已修复，`gen 19` 实听确认 Leon 与 Ashley 在 `Ctrl` 切换下均已播放中文。
