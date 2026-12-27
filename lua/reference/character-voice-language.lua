-- Run via pnpm debug lua --file lua/reference/character-voice-language.lua.
-- Chapter 23100: index 0 = Leon, 1 = Ashley, 2 = Ashley then Leon.
local chapter = 23100
local index = 2
local mode = "conv" -- conv, radio, or event

local messages = assert(sdk.get_managed_singleton("chainsaw.MessageManager"))
local manager = assert(messages:call("get_DialogManager"))
for _, name in ipairs({"_CurrHandleList", "_ReqHandleList"}) do
    assert(manager:get_field(name):call("get_Count") == 0, "Wait for current dialogue")
end
local director = assert(sdk.get_managed_singleton("chainsaw.DialogSessionDirector"))
local chapters = assert(director:get_field("_ChapterUserdata"))
assert(chapters:call("ContainsKey", chapter), "Chapter dialogue unavailable")
local units = chapters:call("get_Item", chapter):get_field("_DialogSessionList")
assert(index >= 0 and index < units:get_size(), "Dialogue index out of range")
local unit = units:get_element(index)
assert(unit:get_field("_Enable"), "Dialogue is disabled")
local guid = unit:get_field("_DialogMessage")

local handle
if mode == "event" then
    handle = manager:call("requestEventConv", guid)
else
    assert(mode == "conv" or mode == "radio", "Unknown dialogue mode")
    local args = sdk.create_instance("chainsaw.gui.MessageHandleRequestArgs")
    args:call(".ctor()")
    args:set_field("AnalyzeType", 1)
    handle = manager:call(mode == "radio" and "requestRadioConv" or "requestConv", guid, args)
end
assert(handle, "Dialogue request declined")
local param = assert(handle:get_field("<SoundParam>k__BackingField"))
local lines = {}
for i = 0, param:call("get_DataCount") - 1 do
    local data = param:call("get", i)
    local is_voice = data:get_type_definition():get_full_name() == "chainsaw.gui.MessageSoundParam.VoiceData"
    lines[#lines + 1] = {
        trigger = data:get_field("TriggerId"),
        speaker = is_voice and data:call("getSpeakerId") or nil,
    }
end
return { chapter = chapter, index = index, mode = mode, lines = lines }
