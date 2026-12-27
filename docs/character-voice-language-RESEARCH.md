# RE4R 人物语音语言替换 `RESEARCH`

记录日期为 2026-12-27。本文记录按角色路由语音的原生入口、纯内存 Wwise 银行及早期验证过程。产品行为见[音频规格](rustic-trainer-SPEC.md#音频)，操作步骤和已实听的场景见[人物语音复验](audio-VERIFICATION.md#人物语音复验)。

## 目标

在不修改游戏文件、不切换全局游戏语言、不 hook Wwise 私有虚表的前提下，实现按角色覆盖语音语言（例如：游戏全局保持 English，但指定 Leon / Ashley / Ada / Luis 等角色说简体中文或日语）。

## 实机调研结论

早期探针使用 PID `34820`、章节 `23200` 和 `23100`。`via.ResourceManager::get_Language()` 与 `via.simplewwise.Driver::get_Language()` 均返回 `1`（English）。下列银行数量、体积和对象 ID 来自当时的本地游戏版本。

### 1. 本地 PAK 已包含全部 9 种语音包

所有相关文件位于 `re_chunk_000.pak` 或 `re_chunk_000.pak.patch_003.pak`（语言后缀：`en` / `ja` / `zhcn` / `fr` / `it` / `de` / `es` / `ru` / `ptbr`）：

| 用途 | 路径（`natives/stm/_chainsaw/sound/wwise/`） | 压缩/体积示例 |
| --- | --- | --- |
| Leon 动作语音 | `ch_cha0_voice.sbnk.1.x64.{lang}`、`ch_cha0_voice_media.sbnk.1.x64.{lang}` | 61 KB / 3.15 MB（全 9 种） |
| Leon 情绪语音 | `ch_cha0_voice_emo.sbnk.1.x64.{lang}`、`ch_cha0_voice_emo_media.sbnk.1.x64.{lang}` | 25 KB / 134 KB（全 9 种） |
| Ashley 动作语音 | `ch_cha1_voice.sbnk.1.x64.{lang}`、`ch_cha1_voice_media.sbnk.1.x64.{lang}` | 22 KB / 832 KB（全 9 种） |
| Ada 动作语音 | `mc_chi4_vo.sbnk.1.x64.{lang}`、`mc_chi4_vo_media.sbnk.1.x64.{lang}` | 37 KB / 1.45 MB（全 9 种） |
| Luis 动作语音 | `ch_cha7_voice.sbnk.1.x64.{lang}`、`ch_cha7_voice_media.sbnk.1.x64.{lang}` | 9.7 KB / 406–443 KB |
| **常驻剧情对话（1,688 条触发）** | **`ch_dialogue_voice.sbnk.1.x64.{lang}`**（Zstd） + **`ch_dialogue_voice.spck.1.x64.{lang}`**（AKPK 索引） + **`streaming/ch_dialogue_voice.spck.1.x64.{lang}`**（未压缩原始 `.wem`） | 142 KB / 25 KB / **13.9 MB** |
| **常驻剧情对话 1st** | **`ch_dialogue_voice_1st.sbnk.1.x64.{lang}`** + **`.spck`** + **`streaming/*.spck`** | 11.7 KB / 1.9 KB / **0.65 MB** |

### 2. 跨语言 `BKHD` 碰撞与 `UnloadBank` 行为

- 同一语音库的 `.en` / `.ja` / `.zhcn` 版本共享完全相同的 `bankId`（例如 `ch_cha0_voice_media.sbnk` 均为 `0x891e72b7`），仅 `langId` 不同（`en = 0x28ccf006`, `ja = 0x77ba6750`, `zhcn = 0xeb588b30`）。
- 实机调用 `re4.exe` 导出的 `AK::SoundEngine::UnloadBank(bank_id, nullptr)` 对游戏已加载的 `ch_cha0_voice*` 全部返回 **`AKRESULT=54`（`AK_IDNotFound`）**；而 `AK::SoundEngine::LoadBankMemoryCopy` 均返回 **`AKRESULT=1`（`AK_Success`）**。
- 单独调用 `via.simplewwise.Driver.set_Language(13)` 不会切换已加载对话库的播放语言。

### 3. 剧情对话链路定位

- `chainsaw.DialogManager.requestConv` 返回 `chainsaw.ConvMessageParamHandle`，其 `<SoundParam>k__BackingField`（`chainsaw.gui.MessageSoundParam`）的 `_Datas` 保存了 `TriggerId`（例如 `chapter 23100 idx: 0` 对应 `TriggerId = 992632722`）。
- 全局常驻 GameObject **`snd_prfb_resident_conv`** 挂载 **`chainsaw.SoundConvContainer`**，持有：
  - `ch_dialogue_voice.sbnk`（1,688 条触发）与 `ch_dialogue_voice_1st.sbnk`
  - **`_ReqIdContainerDict : Dictionary<UInt32, chainsaw.SoundCharacterContainer>`**，按运行时请求 ID 查发声角色容器。登记时机和用法见下方 Step 2。
- `ch_dialogue_voice.sbnk` 内的 `Event`（type `4`）→ `Action`（type `3`, `0x0403`）→ `Sound`（type `2`, `streamType = 2` 流式）结构清晰，不同语言版本的 `EventId / ActionId / SoundId` **完全相同**，仅 `sourceId`（`.wem` ID）不同：
  - 例：`Event 2802250425` → `Action 557593660` → `Sound 218754272`
    - `en`：`sourceId = 0x050241be`
    - `zhcn`：`sourceId = 0x39b924cf`（在 `streaming/ch_dialogue_voice.spck.1.x64.zhcn` 中已验证为 `7694` 字节 `RIFF/WAVE` `.wem`）
    - `ja`：`sourceId = 0x1b872296`
- **关键字节细节**：Wwise `v140` 的 `Action`（type `3`, 18 字节）在偏移 `14..18` 处保存 `bankID`，克隆时**必须**同步改写为新合成银行的 `bankId`。

### 4. 历史原型（`gen 5` 实听通过）

此原型验证了英文游戏下的简中 Leon。修改共享 `SoundTriggerInfo` 的做法已由 Step 2 的单请求路由取代。

1. 从 PAK 读取目标语言的 `ch_dialogue_voice.sbnk.1.x64.{lang}`（`ruzstd` 解压）、`.spck` 索引（`AKPK`）与 `streaming/*.spck` 原始 `.wem`。
2. 现场合成内存 `BKHD`（`ver = 140`、独立 `bankId`、`langId = 0`）：
   - `DIDX`：填入所有引用的 `(sourceId, offset, size)`
   - `DATA`：拼接对应的原始 `.wem` 字节
   - `HIRC`：克隆 `Sound`（将 `streamType` 从 `2` 流式改为 `0` 内存播放，更新 `mediaSize`，保留原有总线/衰减/音量/音高参数）、`Action`（指向新 `soundId` 和新 `bankId`）、`Event`（指向新 `actionId`）
3. 调用 `AK::SoundEngine::LoadBankMemoryCopy` 加载合成银行（`AKRESULT=1`）。
4. 将 `chainsaw.SoundConvContainer` 中对应 `SoundTriggerInfo._EventId` 重映射为合成 `eventId`。
5. 切回 `Follow game`、切换语言或热重载时，还原 `_EventId` 并通过 `AK::SoundEngine::UnloadBank` 卸载合成银行。

## 分步实施记录

1. **Step 1（批量覆盖对话银行，✅ 已完成并实听验证）**：已去掉单句 `PROOF_*` 硬编码，在 [action_voice.rs](../src/game/action_voice.rs) 中实现 `build_spck_stream_map` 与 `build_in_memory_dialogue_pack_bank`，单次扫描批量合成 `ch_dialogue_voice.sbnk` 与 `ch_dialogue_voice_1st.sbnk` 中所有可映射的 `Event -> Action -> Sound (streamType=2)` 条目（`DATA` 按 `sourceId` 去重并 16 字节对齐，改写 `streamType = 0` 和 `Action.bankID`）。已在 `gen 6`（`PID: 34820`）实机验证：`6 bank(s) loaded, 1278 dialogue trigger(s) remapped`，`chapter 23100 idx: 0` 在英文游戏下实听确认为日语（`ja`）与简体中文（`zhcn`），并补充单测 `batch_dialogue_bank_synthesis_remaps_events_and_dedups_media`（`cargo test` 163 passed）。

### Step 2 按说话人路由

- `SoundContainer.createRequestInfo` 把共享 `SoundTriggerInfo` 复制到派生类型 `soundlib.SoundManager.RequestInfo`。`SoundConvContainer.trigger(RequestInfo)` 读取这一份请求的 `_TriggerId` 来匹配说话人，并只在该请求上改写 `_EventId`。这也避开了 Sound Player 在 `createRequestInfo` 上监听时长的 hook。
- `_ReqIdContainerDict` 使用运行时 `RequestId` 为键。章节 `23100` 的对照中，`trigger` 返回后，两个新请求分别能反查到 `SoundCharacterContainer._CharaContext` 的 `KindID=100000`（Leon）和 `200030`（Ashley）。在进入方法时，新的请求可能尚未登记。`DialogManager.OnStartSingleConvMessage` 传递 `CharacterKindID`，接口上没有与声音请求匹配的 TriggerId。
- 播放前按请求的 `TriggerId` 匹配 `DialogManager` 当前和排队句子的 `MessageSoundParam.VoiceData`，从 `getSpeakerId()` 取得说话人。游戏说话人表将 `cha000`、`cha100`、`cha200`、`cha300` 分别标为 Leon、Ashley、Ada、Luis。已有的请求容器映射可按 `KindID` 补充缺失的元数据。如果说话人有冲突或无从确认，保留游戏事件。
- [dialogue_voice.rs](../src/game/dialogue_voice.rs) 按实际配置加载两份常驻合成银行。语言与银行各有独立的 `id_base`，各类型 Wwise 对象与内嵌媒体占用互不重叠的 ID 段。英文实机中，`zhcn` 与 `ja` 各产出 1,190 个可路由的原始事件 ID。这个数量按事件计，Step 1 的 1,278 则按触发行计。同语言的角色共享银行，最后一个角色解除该覆盖或热重载时卸载。

### Step 3 每角色设置与验证

**Player → Visibility & Stealth → Character voice languages** 为四个角色分别提供九种游戏语音和 **Follow game**。旧 `action_voice_language` 值读入 Leon，新配置保存为 `character_voice_languages`。Leon 的动作语音预设使用所选声音角色的语言。该设置覆盖可合成的常驻对白，以及主线过场和通讯中可确认归属的独立角色对白轨。

使用[对白探针](../lua/reference/character-voice-language.lua)复现，实听与场景覆盖见[人物语音实测记录](audio-VERIFICATION.md#人物语音实测记录)。

### 主线原生过场和通讯

- 原生通讯的 `VoiceData.getSpeakerId()` 可返回共用发声对象。例如，通讯目录 `CH_Mes_Main_Radio_0014` 中的 Ada 句子与 Leon 都返回 `cha000`。常驻逐句播放使用 `via.gui.message.getName(Guid)` 返回的内部资源名确认 `cha200_Radio` 等作者标记。
- 抽查的 `csa411` 和 `csa413` 通讯头像视频只包含画面，声音走场景银行。`RadioMovieHolder_413` 引用 `snd_cont_csa413_fl00`，它又引用对白和音效两组触发。`ch_csa413_dialogue.sbnk` 的两条对白轨分别是 `Play_csa413_00_dialogue_cha0`（Leon）和 `Play_csa413_00_dialogue_cha3_Radio`（Luis）。两轨的 TriggerId 相同，按 Wwise EventId 区分。抽查的常驻事件缺失目标 SoundId，头像视频实际使用另外的场景事件。
- 主线 `ch_csa*_dialogue`、`ch_csb*_dialogue` 银行中，事件名的 `cha0`、`cha1`、`cha2`、`cha3` 标明角色。`SoundCutSceneContainer.trigger(RequestInfo)` 转发给 `SoundContainerApp.trigger(RequestInfo)`，在后者中只更新当前请求的事件。两种媒体来源分别为银行内 `DIDX/DATA` 和 `.spck` 中的完整 WEM。使用预取的 Sound 节点需要复制 `.spck` 完整媒体，并写入独立的内存银行。未能确认角色或媒体的事件继续使用游戏原始资源。
- 部分角色轨从父级 Actor-Mixer 继承输出总线。`csa411` 中 Leon 的 `OverrideBusId` 为 `0`，Luis 的轨道则指定了总线。合成银行先于原始场景银行载入时，Leon 的中文事件虽取得 `PlayingId`，仍可能听不到声音。对依赖继承的场景轨，合成时沿原始 Actor-Mixer 链取第一个非零输出总线并写入 Sound 节点。`gen 13` 重播同一通讯，实听确认 Leon 简中及 Luis 俄语。

### Ctrl 队友指令语音（✅ 已修复并实听验证，2026-12-27）

- **排查结论**：`ch_cha1.sbnk` 中 `Event 3052338289`（`Trigger 3316155454 / 3998265554`，Switch Container `262301554`）的 4 个子节点经核对均为 `ch_cha1_media.sbnk` 中的无语言衣物/装备音效（如 `sourceId 15794127` / `838840867`），并非回应人声。通过 `SoundContainerApp.trigger` 实机捕获到 Ashley 的真实回应人声位于 **`ch_cha1_voice_emo.sbnk` + `streaming/ch_cha1_voice_emo.spck`**（193 条 `streamType=1` 完整流式 WEM，无 Switch Container，全 9 种语言，例如 `3869448728 / 3637939442`、`3246809536 / 3070323765`）；Leon 同理位于 **`ch_cha0_voice_emo.sbnk` + `streaming/ch_cha0_voice_emo.spck`**（206 条完整流式 WEM）。
- **修复方案**：在 [dialogue_voice.rs](../src/game/dialogue_voice.rs) 新增 `CHARACTER_BANK_SPECS`（`ch_cha0_voice_emo` → `Speaker::Leon`、`ch_cha1_voice_emo` → `Speaker::Ashley`）与独立 ID 段 `character_bank_id_base`，复用现有 `read_dialogue_bank` 合成。`DialogueHook::route_scene` 按 `SoundCharacterContainer._CharaContext.get_KindID()` 与原始 `EventId` 双重匹配，保留 **Follow game** 回退。同时修复了 [action_voice.rs](../src/game/action_voice.rs) 在 `target_lang == game_lang` 时每帧重复打印还原日志的问题。
- **验证**：`gen 18` 实听确认 Ashley `Ctrl` 日语已修复；`gen 19`（`zhcn` 加载 `96` 银行、`1190` 对话、`139` 场景、`399` 角色事件）实听确认 Leon 与 Ashley 按 `Ctrl` 均已播放中文。详见[人物语音实测记录](audio-VERIFICATION.md#人物语音实测记录)。

### 本地 PAK 查询

用 [re4r-pak.ts](../scripts/re4r-pak.ts) 查路径 hash、安装中的语言变体和 Wwise 头部。`<game-dir>` 指 `re4.exe` 所在目录。

```powershell
pnpm exec tsx scripts/re4r-pak.ts hash natives/stm/_chainsaw/sound/wwise/ch_csa413_dialogue.sbnk.1.x64.ru
pnpm exec tsx scripts/re4r-pak.ts variants '<game-dir>' natives/stm/_chainsaw/sound/wwise/ch_csa413_dialogue.sbnk.1.x64
pnpm exec tsx scripts/re4r-pak.ts inspect '<game-dir>' natives/stm/_chainsaw/sound/wwise/ch_dialogue_voice.spck.1.x64.zhcn
```

需要查候选 PAK 路径或 Wwise 结构时，用 `agent-scripts repo list` 复用本地检出，缺少时用 `agent-scripts repo install Ekey/REE.PAK.Tool` 和 `agent-scripts repo install bnnm/wwiser`。候选路径和 Wwise 字段以实际安装中的 PAK、`BKHD` 版本及 HIRC 数据为准。游戏更新后，先确认这些输入再调整事件匹配或合成偏移。
