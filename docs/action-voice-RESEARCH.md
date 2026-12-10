# RE4R 动作语音替换 `RESEARCH` 与实现记录

记录日期为 2026-11-28。本文记录动作语音调研过程、冷启动语音库排查结论与 Native 实现要点。

## 目标与当前状态

目标是在玩家保留 Leon 的控制权、武器和战斗逻辑时，把挥刀喊声、受击、呼吸、冲刺等动作人声换成目标角色的声音。玩家此前已经用 Trainer 改了外观和动作库，实机仍听到 Leon 的挥刀用力声，尤其是连续挥刀后出现的「he-ahhh」。

独立的 **Action voice** 功能（`Original` / `Ada` / `Ashley`）已在 Native Rust 中完成实现（[action_voice.rs](../src/game/action_voice.rs)），入口位于 **Player → Visibility & Stealth**（支持全局搜索 `voice` / `action voice` / `sbnk`）。已在**全新冷启动的 Leon 主线**实机验证 `Ada`、`Ashley`、`Original` 三种人声切换、实际出声与热重载自动还原。武器、场景音和剧情对白不在本功能的替换范围。

## 实机调研历程

1. **确认外观和声源的关系。** 主线章节和场景为 `23300 / 51200`。`CharacterManager.getControlTarget(0)` 与 `getPlayerContextRef()` 都指向 Leon（角色类型 `100000`），身体为 `ch0a0z0_body`，挂载 `chainsaw.SoundCh0a0z0Container`。声源有 727 条扁平触发记录，语音库仍为 `ch_cha0_voice*`。同场景 Ashley 队友身体为 `ch2a1z0_body`，角色类型 `200030`，挂载 `chainsaw.SoundCh2a1z0Container`，有 543 条触发记录和 `ch_cha1_voice*` 音频库。替换模型和动作库时，原角色的声音容器仍在。
2. **抓实际挥刀语音。** 让用户原地连续挥刀。逐次启动 CLI 的采样最初只抓到持续呼吸。随后使用单个 TypeScript 进程循环调用同一个调试管道，逐帧附近读取 `_PlayingVoiceRequestId` 及对应请求，44 秒内得到 211 个样本。实际挥刀时的 `MotionID` 为 `630 / 631`，抓到三种语音触发。通过相同请求 ID 在待机时持续存在、媒体 ID 周期变化的特征识别出呼吸。没有把三个挥刀触发分别绑定到某个精确连段或口型。
3. **验证 Ashley 的事件能从玩家身体播放。** Ashley 在当前场景拥有两个同 ID 的挥刀触发，第三个缺失。用 Ashley 容器的对应 `SoundTriggerInfo` 在 Leon 容器上试听 `2351796027`，请求 `6139733` 获得播放 ID `17365`。请求的发声对象为 `ch0a0z0_body`，证明当前玩家身体可以作为另一角色语音的发声源。
4. **采集原生 Ada 的音频数据。** 在 **Separate Ways** `33200 / 56300`，原生 Ada 类型为 `380000`，身体为 `ch3a8z0_body`。实际挂载的容器是 `chainsaw.SoundCh6i4z0Container`。SDK 中另有 `SoundCh3a8z0Container`，这次实际运行的 DLC 容器名与它不同。分页采完 327 条触发记录，327 个触发 ID 各自唯一。三种挥刀和呼吸均有同 ID 对应。试听 Ada 的 `130488744`，请求 `6469999` 获得播放 ID `18424`。
5. **在 Leon 主线独立测试事件。** 回到主线 `23300 / 51201` 后，复制一条 Leon 的挥刀 `SoundTriggerInfo`。在副本上把事件改成 Ada 的 `130488744`，用原 Leon 容器试听。请求 `6763379` 获得播放 ID `19294`，发声对象仍为 `ch0a0z0_body`，原 Leon 表项的事件 ID 仍为 `2867335396`。之后在主线用资源 API 成功创建了 Ada 普通语音库及其媒体库的 holder。这个进程已进入过 Separate Ways，因此这两项验证只说明该会话中资源可取得、事件可播放。直接启动游戏并进入 Leon 主线时的加载因果、完成时机及释放行为需要另测。
6. **在真实输入下验证临时替换。** 临时更改三条现有挥刀触发的 `_EventId`，然后让用户挥刀。监控抓到触发 `518407763` 进入游戏请求，事件变为 Ada 的 `3711151922`，媒体为 `413016426`，请求 `6853201` 获得播放 ID `19515`，发声对象仍为 `ch0a0z0_body`。用户反馈第一刀像 Ada，后续几刀听起来不像。该轮只捕获到一次目标事件，无法确认后续挥刀是否处于同一个替换窗口或经同一触发路径。探针在退出时逐条恢复旧值，返回 `restored = 3`、`verified = 3`。

同一会话使用的 Trainer 构建为 `2026-11-28 17:52 +08:00`，调研时 Core 代次为 `6`，游戏 PID 为 `1948`。这些值只用于对照旧记录。新测试以本机 `status` 和 `snapshot` 为准。

## 已核对的事件映射

`Trigger ID` 表示游戏动作提交的声音触发。`Event ID` 表示进入音频引擎的播放事件。`Media ID` 是实际选用的一条声音素材，同一个事件可随机选择多条素材。替换时以触发 ID 匹配目标事件，原始和目标事件都需要验证。

| 观察到的场景                     |   Trigger ID | Leon Event ID | Ada Event ID |                    Ashley Event ID |
| -------------------------------- | -----------: | ------------: | -----------: | ---------------------------------: |
| 连续挥刀                         |  `518407763` |  `2480865422` | `3711151922` | `2351796027`（语义兜底，原表缺失） |
| 挥刀动作 `630 / 631` 期间        | `4025439701` |  `2867335396` |  `130488744` |                       `2351796027` |
| 连续挥刀期间另一次短语音         |  `793842317` |  `2867335397` |  `130488745` |                       `2351796026` |
| 空格动作（`MotionID 158 / 160`） |  `316149529` |  `1401815104` | `1395138324` | `2004470592`（语义兜底，原表缺失） |
| 待机呼吸                         | `2235125024` |  `2086827955` | `4112627087` |                       `1096982626` |

上表四种触发在 Leon 侧均属于 `ch_cha0_voice.sbnk`。运行时已看到 Leon、Ashley 两侧的这几条匹配触发都指向同一个头部关节哈希 `935285574`，`_OffsetGameObj` 为空。保留 Leon 原声音位置与请求参数、只替换事件 ID 的方案已有实机支持。

### 整套替换的覆盖边界

- Leon 的普通人声库 `ch_cha0_voice.sbnk` 有 66 项。其中 65 项未静音，4 项虽未静音，但事件 ID 为 `4294967295`。按现有播放器的有效 ID 检查筛选后，剩 61 条有效且未静音的记录。
- 普通人声库中，46 个触发 ID 出现在本次 Ada 章节采到的表中。有一项在两边都静音，剩 45 条有效且未静音的同 ID 候选。其余 16 条有效 Leon 记录在当时的 Ada 表中无同 ID 项。
- Leon 的 `ch_cha0_voice_emo.sbnk` 有 507 条，与本次 Ada 的 327 条表项没有同 ID 交集。这个结果仅说明该表的直接 ID 匹配覆盖率。其内容还需逐类确认才能决定是否纳入动作语音。
- 这些统计来自指定场景的活体容器。它们不保证别的章节、角色模式或语音语言使用同一张表。附录给出本次普通人声的全部 66 行，供实现和验证时复用。已确认真实输入播放的 Ada 事件为 `3711151922`，其余候选需要验证。

### 实际观察到的音频库

所有相关路径均以 `_Chainsaw/Sound/Wwise/` 开头，以下是实测文件名。

| 角色                              | 角色独立的语音库及媒体库                                                                                                                                                            |
| --------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Leon 主线                         | `ch_cha0_voice.sbnk`、`ch_cha0_voice_media.sbnk`、`ch_cha0_voice_emo.sbnk`、`ch_cha0_voice_emo_media.sbnk`                                                                          |
| Ashley 队友                       | `ch_cha1_voice.sbnk`、`ch_cha1_voice_media.sbnk`、`ch_cha1_voice_emo.sbnk`、`ch_cha1_voice_emo_media.sbnk`                                                                          |
| Ada（实际包含 45 条动作事件的库） | **`mc_chi4_vo.sbnk`**（`bankId = 0x88567600`，约 37.9 KB，Zstd 压缩）、**`mc_chi4_vo_media.sbnk`**（约 1.45 MB，未压缩原始 `BKHD`）                                                 |
| Ada Separate Ways 附加库          | `ao_cha8_voice.sbnk`（约 6.5 KB，不含 `130488744` / `3711151922`）、`ao_cha8_voice_media.sbnk`、`ao_cha8_voice_emo.sbnk`、`ao_cha8_voice_emo_media.sbnk`、`ao_cha8_voice_jack.sbnk` |

### 冷启动实机排查与最终加载方案

冷启动主线实测发现两个关键事实：

1. **真正包含 Ada 动作人声事件的库是 `mc_chi4_vo.sbnk` + `mc_chi4_vo_media.sbnk`**，位于本体补丁包 `re_chunk_000.pak.patch_003.pak`（含全部 9 种语音语言后缀 `.en` / `.ja` / `.zhcn` / `.fr` / `.de` / `.it` / `.es` / `.ru` / `.ptbr`）；`ao_cha8_voice.sbnk` 并不包含 `130488744` / `3711151922` 等挥刀动作事件。
2. **仅调 `ResourceManager::create_resource` 不会在冷启动时把未引用的 `.sbnk` 真正加载进 Wwise**（实机内存检查可见目标 `BankResource` 停留在未加载状态，`bank_id = 0`、大小 `0` 字节），而 `AK::SoundEngine::LoadBank(const char*, AkBankID&)` 也会返回 `AK_Fail (2)`（RE 引擎不走 Wwise 默认文件名 I/O）。
3. **最终稳定方案**（[action_voice.rs](../src/game/action_voice.rs)）：读取 `via.ResourceManager::get_Language()` 对应语言后缀（缺失时回退 `en`），按补丁包优先于 `re_chunk_000.pak` 的顺序解析 RE Engine PAK v4 条目表，用纯 Rust `ruzstd` 解压 Zstd 条目得到原始 Wwise `BKHD` 字节流，再调用 `re4.exe` 导出的 `AK::SoundEngine::LoadBankMemoryCopy` 加载进 Wwise。若返回 `AK_BankAlreadyLoaded (69)`（如队友 Ashley 已在场），不接管所有权以免误卸；仅对返回 `AK_Success (1)` 的 bank 记录 `OwnedWwiseBank`，在切回 `Original`、切换预设或热重载时通过 `AK::SoundEngine::UnloadBank` 自动卸载。

## 用过的 API 与源码入口

| 操作                         | API 或字段                                                                                                                                                                                                                                                  |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 获取实际受控角色             | `sdk.get_managed_singleton("chainsaw.CharacterManager")`，然后 `manager:call("getControlTarget", 0)`。`getPlayerContextRef()` 用于对照主线上下文，涉及可玩角色接管时应读取实际的控制对象。                                                                  |
| 获取目标身体、容器和类型     | `context:call("get_KindID")`、`context:call("get_BodyGameObject")`、`body:call("get_Name")`、`body:call("getComponent(System.Type)", sdk.typeof("chainsaw.SoundPlayerContainer"))`。用 `container:get_type_definition():get_full_name()` 读取具体容器类型。 |
| 定位 Ashley 对照样本         | `manager:get_field("<PartnerContextList>k__BackingField")` 经 `get_Count` 检查后用 `get_Item(0)` 读取队友上下文。                                                                                                                                           |
| 读取播放准备情况和活动触发表 | 容器的 `_LoadedData`、`_TriggerInfoList`。列表通过 `get_Count` 和 `get_Item(index)` 从 0 开始遍历。声音表项有 `_TriggerId`、`_EventId`、`_Mute`、`_OffsetJointHash`、`_OffsetGameObj`。                                                                     |
| 按原始资源分组               | 容器的 `<AllTriggerInfoListData>k__BackingField`。每项 `soundlib.SoundTriggerInfoListData` 调 `get_Bank` 与 `get_TriggerInfoList`，holder 调 `get_ResourcePath`。本次所有已确认的动作和呼吸都在普通人声分组。                                               |
| 读取已挂载的资源             | `container:call("get_BankResourceList")`。列表里可能有空 holder，跳过即可。对非空 `via.simplewwise.BankResourceHolder` 调 `get_ResourcePath`，能拿到实际资源路径。                                                                                          |
| 获取当前人声                 | `container:get_field("_PlayingVoiceRequestId")`、`container:call("get_IsPlayingVoice")`、`container:call("get_PlayingVoiceMediaId")`。`4294967295` 表示当前采样没有有效语音请求。                                                                           |
| 用请求 ID 回读播放           | `sdk.find_type_definition("soundlib.SoundManager"):get_field("_RequestInfoDict"):get_data(nil)`。字典有 `ContainsKey` 后再 `get_Item`。请求可读 `_EventId`、`_TriggerId`、`get_PlayingId`、`get_SrcGameObj`。源对象调用 `get_Name`。                        |
| 对照当前动作编号             | 从同一个身体取 `via.motion.Motion` 组件，再 `getLayer(0)` → `get_MotionID`。此次用于关联 `630 / 631`，并未建立所有动作的名字映射。                                                                                                                          |
| 一次性试听                   | `container:call("trigger(soundlib.SoundTriggerInfo)", info)` 返回请求 ID。跨角色试听可以传另一容器已有的表项。本次独立事件试播使用 `row:call("MemberwiseClone()")` 后修改副本的 `_EventId`。                                                                |
| 创建指定音频库 holder        | `sdk.create_resource("via.simplewwise.BankResource", path)` → `resource:create_holder("via.simplewwise.BankResourceHolder")` → `holder:call("get_ResourcePath")`。Native 对应现有 `Api::create_resource_holder`。创建 holder 与实际出声须分别验证。         |
| 停止指定试听请求             | 现有 Native 试听路径使用 `soundlib.SoundManager.stopEventByRequestId`，传发声源、请求 ID 和延时。此次短音自动结束，未调用这个停止方法。                                                                                                                     |

实现时优先阅读以下源码。

- [sound/sfx.rs](../src/sound/sfx.rs) 已定位角色和武器容器并读取触发表。其 `getPlayerContextRef()` 在当前场景可用，处理可玩角色接管时结合实际控制目标。
- [sound/preview.rs](../src/sound/preview.rs) 已实现一次性事件试听、请求 ID 有效性和停止。`0` 与 `u32::MAX` 都被拒绝。
- [sound/transport.rs](../src/sound/transport.rs) 已读取 `_RequestInfoDict`、查播放 ID 和发声对象，并有 `createRequestInfo` 的 Native hook 示例。现有 hook 只为试听补充回调标志，是否适合作为换声入口仍需验证。
- [abi.rs](../src/abi.rs) 有 Native 资源 holder 和对象引用管理。[motion_bank.rs](../src/game/motion_bank.rs) 展示了另一个资源类型的缓存、还原和释放路径。[player_control.rs](../src/game/player_control.rs) 有查询实际玩家控制目标的实现。
- 本机 TDB 导出位于仓库根目录 `temp/il2cpp_dump.json` 和 `temp/sdk_ida/`。本次核对过 `SoundTriggerInfo`、`SoundTriggerInfoListData`、`SoundContainer`、`SoundCharacterContainer`、`SoundManager.RequestInfo` 和 `via.ResourceHolder` 的字段或签名。

## 可复现的读回探针

下列 Lua 可作为独立片段使用。把片段交给 `pnpm debug eval -`，或从本地文件经 `lua --file` 运行。这里的流程只用于声音调研。更多命令参数见 [本地 Lua 调试入口](re4r-debug-TOOLING.md#local-lua-debugger)。

### 获取当前容器、资源和按音频库分组的触发

把下面的共享入口放在后续探针前面。进入能控制角色的关卡后再执行。

```lua
local manager = assert(sdk.get_managed_singleton("chainsaw.CharacterManager"))
local context = assert(manager:call("getControlTarget", 0), "No controlled character")
local body = assert(context:call("get_BodyGameObject"))
local container = assert(body:call("getComponent(System.Type)",
    sdk.typeof("chainsaw.SoundPlayerContainer")))
assert(container:get_field("_LoadedData"), "Sound data not loaded")
```

这个片段输出实际声源、每组的容量和四个已知触发的归属。更换角色后可直接重跑。

```lua
local wanted = {[518407763]=true, [4025439701]=true,
    [793842317]=true, [2235125024]=true}
local groups = assert(container:get_field("<AllTriggerInfoListData>k__BackingField"))
local grouped = {}
for i = 0, groups:call("get_Count") - 1 do
    local group = groups:call("get_Item", i)
    if group then
        local holder = group:call("get_Bank")
        local triggers = group:call("get_TriggerInfoList")
        local rows = {}
        local count = triggers and triggers:call("get_Count") or 0
        for j = 0, count - 1 do
            local row = triggers:call("get_Item", j)
            local id = row and row:get_field("_TriggerId")
            if id and wanted[id] then
                rows[#rows + 1] = {trigger = id, event = row:get_field("_EventId"),
                    muted = row:get_field("_Mute")}
            end
        end
        grouped[#grouped + 1] = {
            bank = holder and holder:call("get_ResourcePath"), count = count, hits = rows
        }
    end
end
return {kind = context:call("get_KindID"), body = body:call("get_Name"),
    container = container:get_type_definition():get_full_name(), grouped = grouped}
```

完整表采集时，逐页读容器的 `_TriggerInfoList`，每页 80 条，从 0 开始。每页同时返回角色类型、具体容器名、总条目数和页偏移。用 `("%u,%u,%s"):format(trigger, event, muted and "1" or "0")` 把每行压成 CSV，再用 `table.concat(rows, "\n")` 返回字符串。在客户端确认所有页来自同一角色、同一容器、同一总条目数，最后核对拼接行数。如果要重建 Leon 普通人声表，应直接从分组里选路径以 `ch_cha0_voice.sbnk` 结尾的列表。`getTriggerInfoIdx` 是带两个 `out Int32` 的布尔 API，直接塞给 Lua 一个 Trigger ID 会得到无意义的 `false`。本次选用了列表遍历。

### 读取当前人声请求

同样在共享入口后执行。这个片段可以反复跑，每次保留时间戳和变化后的结果。

```lua
local request = container:get_field("_PlayingVoiceRequestId")
local dict = sdk.find_type_definition("soundlib.SoundManager")
    :get_field("_RequestInfoDict"):get_data(nil)
local info
if request and request ~= 0 and request ~= 4294967295
    and dict:call("ContainsKey", request) then
    info = dict:call("get_Item", request)
end
local emitter = info and info:call("get_SrcGameObj")
local motion = body:call("getComponent(System.Type)", sdk.typeof("via.motion.Motion"))
local layer = motion and motion:call("getLayer", 0)
return {
    request = request,
    playing = container:call("get_IsPlayingVoice"),
    media = container:call("get_PlayingVoiceMediaId"),
    motion = layer and layer:call("get_MotionID"),
    event = info and info:get_field("_EventId"),
    trigger = info and info:get_field("_TriggerId"),
    playing_id = info and info:call("get_PlayingId"),
    source = emitter and emitter:call("get_Name"),
}
```

### 用副本试听已验证的 Ada 挥刀事件

用在 **Leon 主线**。先确认有可用的目标语音库，且当时没有在运行其他临时换声实验。

```lua
assert(context:call("get_KindID") == 100000, "Leon not active")
local list = assert(container:get_field("_TriggerInfoList"))
for i = 0, list:call("get_Count") - 1 do
    local row = list:call("get_Item", i)
    if row and row:get_field("_TriggerId") == 4025439701 then
        assert(row:get_field("_EventId") == 2867335396, "Unexpected source event")
        local copied = assert(row:call("MemberwiseClone()"))
        assert(copied:get_type_definition():get_full_name() == "soundlib.SoundTriggerInfo")
        copied:set_field("_EventId", 130488744)
        local request = container:call("trigger(soundlib.SoundTriggerInfo)", copied)
        assert(request and request ~= 0 and request ~= 4294967295, "No request ID")
        return {request = request, source_event = row:get_field("_EventId"),
            test_event = copied:get_field("_EventId")}
    end
end
error("Test trigger unavailable")
```

紧接着用请求 ID 回读 `_RequestInfoDict`。以目标事件 ID、预期发声对象、非零 `PlayingId` 加上实际听感判断试听结果。刚入队的请求其 `PlayingId` 可能暂时为 0，短音结束后字典也可能已删除请求。

### 资源获取及原表验证注意事项

在主线的临时 holder 实验中，针对下面两个固定路径对每个资源分别执行 `sdk.create_resource` 和 `create_holder`。在调用前后记 `checkpoint`，确认 `get_ResourcePath` 返回预期值。测试把 holder 留在当次 Lua 的局部引用里，未为后续换声设置长期引用。

```text
_Chainsaw/Sound/Wwise/ao_cha8_voice.sbnk
_Chainsaw/Sound/Wwise/ao_cha8_voice_media.sbnk
```

真实挥刀那一轮通过 Lua 在活动容器的扁平触发表中找准且只改这三条 `_EventId`。先一次性核对三个触发各出现一条、当前值都等于预期的 Leon 事件，才写入表中的 Ada 对应值。用客户端的 `try/finally` 跨多次 Lua 调用托管恢复，看到目标事件后只保留一个短采样窗口。收尾只将仍等于本次临时目标值的字段复原，并读回全部三个原值。这套临时写表方法用于证明效果，产品实现需要处理角色切换、对象生命周期、音频资源和撤销路径。

## 调试中实际遇到的问题

- 用大量 Lua 表直接返回全量触发表会触发 `Lua result has too many entries`。把整表压成单个长字符串仍会触发 `Lua result is too large`。调试桥的可序列化结果预算为 512 个条目和 16,384 字节。分批返回 80 行的紧凑 CSV 已在实机成功。
- 每个 RPC Lua 任务在 `UpdateBehavior` 运行一次，使用独立的全局环境，默认不暴露 `sdk.hook`。适合读数据和单次可逆验证。高频采样使用同一个客户端向 `\\.\pipe\rustic-trainer-debug` 发换行分隔的 JSON-RPC。先 `lua.eval` 提交源码，再用返回的 `job_id` 调 `lua.result`，间隔约 20–30 毫秒轮询单个任务，拿到结果后才提交下一次。直接循环启动 CLI 进程容易错过持续不到一秒的喊声。
- 切关时 `getControlTarget(0)` 可能为空，等关卡能够正常操作再读。若角色或容器在分页中途改变，丢弃这一批并重新采集。
- 只见请求 ID 说明请求进入游戏。此次还核对了请求记录中的目标 Event ID、发声对象、非零 Playing ID，并对照用户听到的第一刀。对未捕获到的后续动作保留不确定性。

## 实现与验收记录

1. **冷启动与资源所有权（已完成）**：已在全新冷启动进程（PID `33836`，未进入 Separate Ways）验证通过 PAK + `ruzstd` + `AK::SoundEngine::LoadBankMemoryCopy` 加载 `mc_chi4_vo_media.sbnk` + `mc_chi4_vo.sbnk`（Ada）及 `ch_cha1_voice_media.sbnk` + `ch_cha1_voice.sbnk`（Ashley），并在切回 `Original`、切换预设及热重载时经 `AK::SoundEngine::UnloadBank` 干净卸载。
2. **整组动作人声重映射（已完成）**：仅扫描 Leon（`KindID = 100000`）的 `<AllTriggerInfoListData>k__BackingField` 中后缀为 `ch_cha0_voice.sbnk` 的分组，按 `(TriggerId, Leon EventId)` 精确校验后重映射（Ada 同 ID 45 条；Ashley 同 ID 27 条 + 语义兜底 34 条，共 61 条全覆盖），保留武器、脚步、表情与剧情对白不变；记录每条被改行的原值并在关闭、切换角色/容器或热重载时只撤销插件拥有的改动。
3. **冷启动实机验收（已完成）**：在冷启动主线实机验证 `Ada`（`4025439701 -> 130488744`，`playing_id: 1313`，`MediaId: 638149910`）、`Ashley`（`4025439701 -> 2351796027`，`MediaId: 415997346`）与 `Original`（`4025439701 -> 2867335396`，`MediaId: 37181144`）三种人声均可直接出声且听感区分明确，热重载自动还原。
4. **Ashley 全量动作语义兜底与空格/挥刀漏音修复（2026-11-28 已完成）**：
   - **问题现象与根因**：早期仅启用同 ID 的 27 条 `ASHLEY_VOICE_MAP` 时，其余 34 条（18 条仅 Ada 有同 ID 映射 + 16 条 Leon 独有）保持原 `_EventId` 不变；由于原版第 9 章非战斗角色 Ashley 的 `ch_cha1_voice.sbnk` 仅有 35 行触发（32 行有效），实机按空格（`316149529`，`MotionBankID 2/2000`、`MotionID 158/160`，Leon 原事件 `1401815104` 含 7 条 303–752ms 短音）与第一刀/连续挥刀（`518407763`、`2542579247`、`2003669359`，Leon 家族 `2480865422/423/424`）仍会触发 Leon 男声。
   - **WEM 时长解析与实机盲测定稿**：直接从 `re_chunk_000.pak` 解析 `ch_cha0_voice.sbnk` / `ch_cha1_voice.sbnk`（`.en`）的 Wwise HIRC 与媒体时长后，针对 `316149529` 实机对比试听了 12 组候选：排除声音偏响的 `2351796026`、惊吓/吸气音 `2810094464`/`2810094494`、喘息 `759030463`、咳嗽 `530302621`、跳落感 `2351796027`/`3986116210` 及试听不佳的 `2351796005`/`958208072`/`759030433`，最终选定 **`2004470592`（5 条 WEM，299–418ms 轻发力）** 作为空格与 `< 560ms` 短动作兜底事件；连续挥刀家族 `518407763` / `2542579247` / `2003669359` 映射为 `2351796027` / `2351796026` / `2351796005`，并按 Leon WEM 时长与动作家族将其余未匹配条目全部补充进 `ASHLEY_FALLBACK_MAP`（34 条）。
   - **热重载与实机核验**：单元测试 `cargo test --quiet action_voice` 3/3 通过；第 7 代热重载核心（`2026-11-28 20:49 +08:00`，PID `33836`）启用 `Ashley` 后日志输出 `ActionVoice: remapped 61 Leon voice trigger(s) to Ashley (2 Wwise bank(s) loaded).`，读回 `ch_cha0_voice.sbnk` 66 行确认 **61/61 有效触发 100% 重映射**、`unmapped` 为空。

## 附录 · 本次 Leon 普通人声库的 66 行

`ada_event_id` 留空表示该 Ada 场景的扁平表没有同 ID 项。`mute` 的 `1` 表示静音。此处记录候选关系，除正文给出的实机证据外，其余条目未逐条试听。几个 Ada 事件被多个触发共享，不能按 Event ID 做反向一一映射。

```csv
trigger_id,leon_event_id,ada_event_id,leon_mute,ada_mute
22224354,4294967295,,0,
97476465,3338180489,1810645825,0,0
198619862,2867335418,130488758,0,0
225445278,1830083374,3988952834,0,0
241971642,1327437210,3355596162,0,0
245185356,3335216735,4221062435,0,0
312934744,3629514342,852062026,0,0
316149529,1401815104,1395138324,0,0
334207463,351831192,1043487069,0,0
349362017,1374131865,,0,
419213464,3629514360,852062036,0,0
518407763,2480865422,3711151922,0,0
544654109,3335216734,4221062434,0,0
563899485,4294967295,,0,
667389037,1124773542,2577853290,0,0
698755883,2616879467,,0,
712466065,3629514343,852062027,0,0
746781430,712309594,,0,
747765203,354424697,1887090749,0,0
788245862,2533667357,2750806545,0,0
793842317,2867335397,130488745,0,0
802057294,2756548066,,0,
821638833,351831175,1043487043,0,0
859052819,3823369443,,0,
895965152,766308436,3701078472,0,0
903120636,3613472545,1143648749,0,0
967079712,3015419564,2628562136,0,0
988011787,2552219097,2401234173,0,0
1070378329,3335216705,4221062461,0,0
1131008639,2608554633,284793869,0,0
1171838281,1547155907,3320589095,1,1
1173674411,2826996600,2589004252,0,0
1415438227,3015419571,2628562119,0,0
1439743290,582461872,,0,
1460204861,3338180502,1810645854,0,0
1503996723,189170020,,0,
1601259079,374833725,,0,
1773445295,1170680289,1342998181,0,0
1880960747,2635665353,4094074909,0,0
2003669359,2480865424,3711151916,0,0
2163805484,3824505424,,0,
2185972985,2608113479,285632563,0,0
2235125024,2086827955,4112627087,0,0
2329363285,3437297362,4133620318,0,0
2348331568,1559576480,,0,
2409006636,3437297357,4133620289,0,0
2542579247,2480865423,3711151922,0,0
2601317151,374833698,,0,
2793847304,2552219078,2401234146,0,0
2879581708,3015419565,2628562137,0,0
3055322963,3823369443,,0,
3072396392,735982489,,0,
3136955154,3951003302,1261206202,0,0
3149191048,4294967295,,0,
3264731611,1640479118,,0,
3515176367,2755697922,,0,
3794032559,3366271455,4167943987,0,0
3894467164,1762155411,4166347671,0,0
3914362373,4294967295,,0,
3924987161,4031944723,3882706279,0,0
4009049180,2283392463,1443680595,0,0
4025439701,2867335396,130488744,0,0
4083469745,168943928,1545543244,0,0
4129396565,1943198381,4033362373,0,0
4227181169,3526512095,,0,
4260546771,351831193,1043487069,0,0
```
