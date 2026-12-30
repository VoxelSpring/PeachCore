local p = require('peach')
local cell = {1, 0, 0}
local replies = p.run(arg[1], {
    p.load({ schema = 'peach.scene/1', size = {3, 2}, spawn = {0, 0}, blocks = {{cell = cell, block = 4}} }),
    p.get(cell),
    p.path({3, 2}, {0, 0}, {2, 0}),
    p.raycast({0.5, 0.5, 0.5}, {1, 0, 0}, 5),
    p.set(cell, 65536),
    p.set(cell, 0),
    p.raycast({0.5, 0.5, 0.5}, {1, 0, 0}, 5),
    p.get(cell),
})
assert(replies[1].result.version == 1)
assert(replies[2].result.block == 4)
local path = replies[3].result.path
assert(#path == 5 and path[3][1] == 1 and path[3][2] == 1)
assert(replies[4].result.distance == 0.5 and replies[4].result.block == 4)
assert(replies[5].ok == false and #replies[5].error > 0)
assert(replies[6].result.version == 2)
assert(replies[7].ok and replies[7].result == p.null)
assert(replies[8].result.block == 0)
assert(#p.run(arg[1], {}) == 0)
print('Lua bridge passed')
