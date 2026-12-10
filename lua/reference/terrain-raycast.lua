-- Compare two filters on the same downward ray in a playable scene.
-- Use the static castRay overload with a caller-created result.
local physics = sdk.find_type_definition("via.physics.System")
local cast = physics:get_method("castRay(via.physics.CastRayQuery, via.physics.CastRayResult)")
local filter_field = sdk.find_type_definition("chainsaw.CollisionUtil.Filter"):get_field("TerrainAll")
local manager = assert(sdk.get_managed_singleton("chainsaw.CharacterManager"))
local player = assert(manager:call("getPlayerContextRef()"), "Open a playable scene first")
local pos = player:call("get_Position")
local origin = Vector3f.new(pos.x, pos.y + 2, pos.z)
local target = Vector3f.new(pos.x, pos.y - 10, pos.z)
local samples = {}

for _, filter_name in ipairs({ "default", "TerrainAll" }) do
    local query = assert(sdk.create_instance("via.physics.CastRayQuery"))
    local result = assert(sdk.create_instance("via.physics.CastRayResult"))
    query:call("setRay(via.vec3, via.vec3)", origin, target)
    query:call("clearOptions")
    query:call("enableAllHits")
    query:call("enableNearSort")
    query:call("enableFrontFacingTriangleHits")
    if filter_name == "TerrainAll" then
        local filter = assert(filter_field:get_data(nil), "TerrainAll unavailable")
        query:call("set_FilterInfo", filter)
    end
    checkpoint("before castRay " .. filter_name)
    cast:call(nil, query, result)
    checkpoint("after castRay " .. filter_name)
    local count = result:call("get_NumContactPoints")
    local contact = count > 0 and result:call("getContactPoint(System.UInt32)", 0)
    local hit = contact and contact:get_field("Position")
    samples[filter_name] = {
        contacts = count,
        hit = hit and { x = hit.x, y = hit.y, z = hit.z } or nil,
    }
end
return { player = { x = pos.x, y = pos.y, z = pos.z }, samples = samples }
