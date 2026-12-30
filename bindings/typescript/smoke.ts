import assert from 'node:assert/strict';
import { get, load, path, raycast, run, set } from './peach.ts';

const engine = process.argv[2];
const [loaded, read, route, hit, bad, changed, miss, closed] = run(engine, [
  load({ schema: 'peach.scene/1', size: [3, 2], spawn: [0, 0], blocks: [{ cell: [1, 0, 0], block: 4 }] }),
  get([1, 0, 0]),
  path([3, 2], [0, 0], [2, 0]),
  raycast([0.5, 0.5, 0.5], [1, 0, 0], 5),
  set([1, 0, 0], 65536),
  set([1, 0, 0], 0),
  raycast([0.5, 0.5, 0.5], [1, 0, 0], 5),
  get([1, 0, 0]),
]);
assert(loaded.ok && loaded.result.version === 1);
assert(read.ok && read.result.block === 4);
assert(route.ok);
assert.deepEqual(route.result.path, [[0, 0], [0, 1], [1, 1], [2, 1], [2, 0]]);
assert(hit.ok && hit.result?.distance === 0.5 && hit.result.block === 4);
assert(!bad.ok && bad.error);
assert(changed.ok && changed.result.version === 2);
assert(miss.ok && miss.result === null);
assert(closed.ok && closed.result.block === 0);
assert.deepEqual(run(engine, []), []);
assert.throws(() => run(engine + '.missing', [get([0, 0, 0])]));
console.log('TypeScript bridge passed');
