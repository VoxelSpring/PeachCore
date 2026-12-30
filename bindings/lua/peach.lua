local json = require('dkjson')
local M = { null = json.null }

function M.load(scene) return { op = 'load', scene = scene } end
function M.get(cell) return { op = 'get', cell = cell } end
function M.set(cell, block) return { op = 'set', cell = cell, block = block } end
function M.path(size, start, goal) return { op = 'path', size = size, start = start, goal = goal } end
function M.raycast(origin, direction, limit)
    return { op = 'raycast', origin = origin, direction = direction, limit = limit }
end

local windows = package.config:sub(1, 1) == '\\'
local function quote(path)
    assert(type(path) == 'string' and path ~= '' and not path:find('%c'), 'invalid path')
    if windows then
        assert(not path:find('["%%!]'), 'unsafe Windows path')
        return '"' .. path .. '"'
    end
    return "'" .. path:gsub("'", "'\\''") .. "'"
end

local function decode(line, index)
    local r, pos, err = json.decode(line, 1, json.null)
    if err or line:sub(pos):find('%S') or type(r) ~= 'table'
        or not ((r.ok == true and r.result ~= nil) or (r.ok == false and type(r.error) == 'string')) then
        error('invalid peach reply ' .. index .. ': ' .. (err or line))
    end
    return r
end

-- Only trusted engine and temporary file paths enter the shell. All scene data stays in JSONL.
function M.run(engine, commands)
    if #commands == 0 then return {} end
    local exe = quote(engine)
    local file = os.tmpname()
    if windows and file:sub(1, 1) == '\\' then file = assert(os.getenv('TEMP')) .. file end
    local function execute()
        local cmd = exe .. ' bridge ' .. quote(file)
        if windows then cmd = '"' .. cmd .. '"' end
        local lines = {}
        for i, request in ipairs(commands) do lines[i] = json.encode(request) end
        local input = assert(io.open(file, 'wb'))
        local written, problem = input:write(table.concat(lines, '\n'), '\n')
        local closed, close_error = input:close()
        assert(written, problem)
        assert(closed, close_error)
        local pipe = assert(io.popen(cmd, 'r'))
        local output, read_error = pipe:read('a')
        local ok, reason, code = pipe:close()
        assert(ok, 'peach bridge failed: ' .. tostring(reason) .. ' ' .. tostring(code))
        assert(output, read_error)
        local replies = {}
        for line in output:gmatch('[^\r\n]+') do
            replies[#replies + 1] = decode(line, #replies + 1)
        end
        assert(#replies == #commands, 'unexpected peach reply count')
        return replies
    end
    local ok, result = pcall(execute)
    os.remove(file)
    if not ok then error(result, 2) end
    return result
end

return M
