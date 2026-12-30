import { execFileSync } from 'node:child_process';

export type Cell = readonly [number, number, number];
export type Point = readonly [number, number];
export type Scene = {
  schema: 'peach.scene/1'; size: Point; spawn: Point;
  blocks: readonly { cell: Cell; block: number }[];
};
export type Hit = { cell: Cell; block: number; distance: number };
export type Reply<T> = { ok: true; result: T } | { ok: false; error: string };

export const load = (scene: Scene) => ({ op: 'load', scene } as const);
export const set = (cell: Cell, block: number) => ({ op: 'set', cell, block } as const);
export const get = (cell: Cell) => ({ op: 'get', cell } as const);
export const path = (size: Point, start: Point, goal: Point) => ({ op: 'path', size, start, goal } as const);
export const raycast = (origin: Cell, direction: Cell, limit: number) =>
  ({ op: 'raycast', origin, direction, limit } as const);

export type Command = ReturnType<typeof load | typeof set | typeof get | typeof path | typeof raycast>;
type Results = {
  load: { version: number };
  set: { version: number };
  get: { version: number; block: number };
  path: { path: Point[] | null };
  raycast: Hit | null;
};
type Replies<T extends readonly Command[]> = { [K in keyof T]: Reply<Results[T[K]['op']]> };

const vector = (v: unknown, length: number) =>
  Array.isArray(v) && v.length === length && v.every(Number.isSafeInteger);
const block = (v: number) => Number.isInteger(v) && v >= 0 && v <= 65535;

function decode(line: string, cmd: Command, index: number) {
  const reply = JSON.parse(line);
  if (reply?.ok === false && typeof reply.error === 'string') return reply;
  if (reply?.ok === true) {
    const value = reply.result;
    switch (cmd.op) {
      case 'raycast':
        if (value === null || (vector(value?.cell, 3) && block(value.block)
          && Number.isFinite(value.distance) && value.distance >= 0)) return reply;
        break;
      case 'path':
        if (value?.path === null || (Array.isArray(value?.path)
          && value.path.every((p: unknown) => vector(p, 2)))) return reply;
        break;
      default:
        if (Number.isSafeInteger(value?.version) && value.version >= 0
          && (cmd.op !== 'get' || block(value.block))) return reply;
    }
  }
  throw new Error('Invalid peach reply for command ' + (index + 1));
}

/** One call starts one isolated world. A rejected command leaves other replies accessible. */
export function run<const T extends readonly Command[]>(engine: string, commands: T): Replies<T> {
  if (!commands.length) return [] as unknown as Replies<T>;
  const output = execFileSync(engine, ['bridge', '-'], {
    input: commands.map(c => JSON.stringify(c)).join('\n') + '\n',
    encoding: 'utf8', windowsHide: true, timeout: 30000, maxBuffer: 32 * 1024 * 1024,
  });
  const lines = output.trimEnd().split(/\r?\n/);
  if (lines.length !== commands.length) throw new Error('Unexpected peach reply count');
  return commands.map((cmd, i) => decode(lines[i], cmd, i)) as Replies<T>;
}
