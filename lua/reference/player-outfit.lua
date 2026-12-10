-- Run from the Trainer debug CLI with: lua --file <path>
-- Leave both values nil to inspect the current outfit and catalog.
-- Set both to request a change. In the verified Leon scene, 2384654012
-- was the original preset and 160198385 changed the body to cha002.
local expected_preset = nil
local target_preset = nil

local manager = assert(sdk.get_managed_singleton("chainsaw.CharacterManager"))
local player = assert(manager:call("getPlayerContextRef()"), "Player unavailable")
assert(player:call("get_Setupped"), "Player is still initializing")
local kind = player:call("get_KindID")
local costume = assert(manager:call("get_CostumeManager"))
local catalog = assert(costume:get_field("Catalog"))
assert(catalog:call("ContainsKey", kind), "Player costume catalog unavailable")
local presets = catalog:call("get_Item", kind):call("get_DataList")

local current = player:call("get_CostumePresetID")
if target_preset ~= nil then
    assert(current == expected_preset, "Current preset changed since inspection")
    assert(not player:call("get_IsCostumeChanging"), "A costume request is pending")
    assert(costume:call("isExistAsset", kind, target_preset), "Preset unavailable for this character")
    if target_preset ~= current then
        manager:call("requestCostumeChange", player, target_preset, nil)
    end
    -- Run the read-only form again on a later frame to verify completion.
    return { requested = target_preset, previous = current, kind = kind,
        changing = player:call("get_IsCostumeChanging") }
end

local keys = presets:call("getKeys")
local values = presets:call("getValues")
local available = {}
for index = 0, math.min(keys:call("get_Length"), 64) - 1 do
    local id = keys:call("Get(System.Int32)", index)
    local data = values:call("Get(System.Int32)", index)
    local parts = data and data:call("get_Prefabs")
    local part = parts and parts:call("get_Length") > 0 and parts:call("Get(System.Int32)", 0)
    local prefab = part and part:call("get_PrefabController")
    available[#available + 1] = { id = id, prefab = prefab and prefab:call("get_ResourcePath") or nil }
end
return { context = string.format("%x", player:get_address()), kind = kind, preset = current,
    changing = player:call("get_IsCostumeChanging"), outfits = available }
