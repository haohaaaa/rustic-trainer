local directory = "rustic-trainer/debug-ipc-v1/"
local boot = ("%s-%.9f-%s"):format(os.time(), os.clock(), tostring({}))
local last_poll, last_hello, sequence = -1, -1, 0
local session, claim, completed, last_job

local function read(name)
    local ok, data = pcall(fs.read, directory .. name)
    if not ok or data == "" then return nil end
    local decoded, value = pcall(json.load_string, data)
    return decoded and type(value) == "table" and value or nil
end

local function write(name, value, append)
    local ok, encoded = pcall(json.dump_string, value)
    if not ok or type(encoded) ~= "string" or encoded == "" then return false, "serialization" end
    local opened, file = pcall(io.open, directory .. name, append and "ab" or "wb")
    if not opened or not file then return false, "io" end
    local write_ok, written = pcall(file.write, file, encoded, append and "\n" or "")
    local close_ok, closed = pcall(file.close, file)
    if not (write_ok and written and close_ok and closed) then return false, "io" end
    return true
end

local function clip(text, limit)
    if not utf8.len(text) then return "[invalid UTF-8]" end
    if #text <= limit then return text end
    local next_character = utf8.offset(text, 0, limit)
    return text:sub(1, next_character - 1) .. "..."
end

local function json_value(value, seen, budget, depth)
    local kind = type(value)
    if kind == "nil" or kind == "boolean" then return value end
    if kind == "number" and value == value and math.abs(value) < math.huge then return value end
    if kind == "string" and utf8.len(value) then
        budget.bytes = budget.bytes - #value
        assert(budget.bytes >= 0, "Lua result is too large")
        return value
    end
    assert(kind == "table", "Return a JSON value. Convert SDK objects to Lua tables first.")
    assert(depth < 24 and not seen[value], "Lua result has excessive nesting or a cycle")
    seen[value] = true
    local copy = {}
    local count, array = 0, nil
    for key, child in next, value do
        count = count + 1
        budget.items = budget.items - 1
        assert(budget.items >= 0, "Lua result has too many entries")
        local numeric = type(key) == "number" and key >= 1 and math.type(key) == "integer"
        assert(numeric or (type(key) == "string" and utf8.len(key)), "Use JSON object keys or array indices")
        assert(array == nil or array == numeric, "Lua result mixes array indices and object keys")
        array = numeric
        if not numeric then
            budget.bytes = budget.bytes - #key
            assert(budget.bytes >= 0, "Lua result is too large")
        end
        copy[key] = json_value(child, seen, budget, depth + 1)
    end
    if array then
        for index = 1, count do assert(copy[index] ~= nil, "Lua result array has a gap") end
    end
    seen[value] = nil
    return copy
end

local function environment(emit, checkpoint)
    local env = {
        assert = assert, error = error, ipairs = ipairs, next = next, pairs = pairs,
        pcall = pcall, select = select, tonumber = tonumber, tostring = tostring,
        type = type, xpcall = xpcall, print = emit, checkpoint = checkpoint,
        screenshot = function(path, include_ui)
            local req_id = ("%s-%d"):format(boot, sequence)
            local ok, err = write("screenshot-req.json", {
                id = req_id,
                path = type(path) == "string" and path or nil,
                include_ui = include_ui == true,
            }, false)
            assert(ok, "Failed to queue screenshot: " .. tostring(err))
            return { queued = true, id = req_id }
        end,
        screenshot_result = function()
            return read("screenshot-res.json")
        end,
        math = {}, string = {}, table = {}, utf8 = {}, sdk = {},
        Vector2f = Vector2f, Vector3f = Vector3f, Vector4f = Vector4f,
        Quaternion = Quaternion, Matrix4x4f = Matrix4x4f,
        json = { dump_string = json.dump_string, load_string = json.load_string },
        log = { info = emit, warn = emit, error = emit, debug = emit },
    }
    for name, library in pairs({ math = math, string = string, table = table, utf8 = utf8, sdk = sdk }) do
        for key, value in pairs(library) do
            if name ~= "sdk" or (type(key) == "string" and not key:find("hook", 1, true)) then
                env[name][key] = value
            end
        end
    end
    env._G = env
    return env
end

local function traceback(message)
    local text = tostring(message)
    if type(debug) == "table" and type(debug.traceback) == "function" then
        text = debug.traceback(text, 2)
    end
    return clip(text, 4096)
end

local function bridge_error(job, kind, message)
    return {
        id = job.id, session = job.session, boot = boot, ok = false,
        stdout = "", error = { kind = kind, message = message },
    }
end

local function trace_writer(job)
    local safe_session = #job.session == 32 and job.session:match("^[0-9a-f]+$")
    assert(safe_session and job.id:match("^" .. job.session .. "%-[0-9]+$"), "Invalid trace job ID")
    local name, index = "trace-" .. job.id .. ".jsonl", 0
    return function(event, label, ok)
        local written = write(name, {
            job_id = job.id, sequence = index + 1, timestamp = os.time(),
            event = event, label = label, ok = ok,
        }, true)
        if written then index = index + 1 end
        return written
    end
end

local function evaluate(job)
    local started = os.clock()
    local output, bytes = {}, 0
    local trace = job.trace == true and trace_writer(job)
    if trace and not trace("start") then
        return bridge_error(job, "trace", "Could not open the Lua trace file")
    end
    local checkpoints = 0
    local function checkpoint(label)
        if not trace then return end
        assert(type(label) == "string" and #label > 0 and #label <= 256 and utf8.len(label),
            "Checkpoint label must contain 1–256 UTF-8 bytes")
        assert(checkpoints < 64, "Lua trace checkpoint limit reached")
        assert(trace("checkpoint", label), "Could not persist the Lua checkpoint")
        checkpoints = checkpoints + 1
    end
    local function emit(...)
        if bytes >= 8192 then return end
        local values = table.pack(...)
        local parts = {}
        for index = 1, math.min(values.n, 64) do
            parts[index] = clip(tostring(values[index]), 1024)
        end
        local line = clip(table.concat(parts, "\t"), 8192 - bytes)
        output[#output + 1] = line
        bytes = bytes + #line + 1
    end

    local chunk, parse_error = load(job.source, "trainer:" .. job.id, "t", environment(emit, checkpoint))
    local ok, value, failure
    if not chunk then
        ok, failure = false, { kind = "syntax", message = clip(parse_error, 4096) }
    else
        local function budget()
            if os.clock() - started > 0.15 then error("Lua instruction time budget exceeded", 0) end
        end
        local hook_installed, previous_hook, mask, count
        if type(debug) == "table" and type(debug.gethook) == "function" and type(debug.sethook) == "function" then
            local inspected
            inspected, previous_hook, mask, count = pcall(debug.gethook)
            if inspected and (previous_hook == nil or type(previous_hook) == "function") then
                hook_installed = pcall(debug.sethook, budget, "", 10000)
            end
        end
        ok, value = xpcall(function()
            return json_value(chunk(), {}, { bytes = 16384, items = 512 }, 0)
        end, traceback)
        if hook_installed then
            if previous_hook then
                debug.sethook(previous_hook, mask, count)
            else
                debug.sethook()
            end
        end
        if not ok then failure, value = { kind = "runtime", message = tostring(value) }, nil end
    end
    if trace and not trace("finish", nil, ok) and ok then
        ok, failure = false, { kind = "trace", message = "Could not persist the final Lua trace record" }
    end
    return {
        id = job.id, session = job.session, boot = boot, ok = ok,
        value = value, error = failure, stdout = table.concat(output, "\n"),
        elapsed_ms = (os.clock() - started) * 1000,
    }
end

local function same(value, id)
    return value and value.session == session and value.boot == boot and value.id == id
end

re.on_application_entry("UpdateBehavior", function()
    local now = os.clock()
    if now - last_poll < 0.05 then return end
    last_poll = now
    local control = read("control.json")
    if not control or type(control.session) ~= "string" or type(control.expires) ~= "number"
        or control.expires < os.time() then
        return
    end
    if session ~= control.session then
        session, claim, completed, last_job, last_hello = control.session, nil, nil, nil, -1
    end
    if now - last_hello >= 0.5 then
        sequence = sequence + 1
        write("hello.json", { session = session, boot = boot, sequence = sequence, checkpoint_trace = true })
        last_hello = now
    end
    if completed then
        local marker = { id = completed.id, session = session, boot = boot }
        local written, failure = write("result.json", completed)
        if failure == "serialization" then
            completed = bridge_error(completed, "serialization", "REFramework could not encode the Lua result")
            written = write("result.json", completed)
        end
        if written and write("commit.json", marker) then completed = nil end
        return
    end
    if claim then
        local permit = read("permit.json")
        if same(permit, claim.id) then
            local job = claim
            last_job, claim = job.id, nil
            local ok, result = xpcall(evaluate, traceback, job)
            completed = ok and result or bridge_error(job, "bridge", result)
        end
        return
    end
    local job = read("offer.json")
    if job and type(job.id) == "string" and job.id ~= last_job and same(job, job.id)
        and type(job.source) == "string" and #job.source <= 65536 then
        if write("claim.json", { id = job.id, session = session, boot = boot }) then claim = job end
    end
end)
