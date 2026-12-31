// Classic script so the editor also works from file://, without a local server.
const PeachScene = (() => {
  const packs = typeof module === 'object' ? require('./packs.js') : PeachPacks;
  const objects = typeof module === 'object' ? require('./objects.js') : PeachObjects;
  const schema = 'peach.scene/1';
  const limits = Object.freeze({blocks:1048576, chunks:8192, axis:4096, height:256, bytes:64*1024*1024, objectsBytes:8*1024*1024, draw:24000});
  const limit = limits.blocks;
  const materials = ['空格', '青石', '木材', '青草', '黄铜', '水面', '花瓣'];
  const key = (x, y, z) => (y * limits.axis + z) * limits.axis + x;
  const cell = id => [id % limits.axis, Math.floor(id / (limits.axis * limits.axis)), Math.floor(id / limits.axis) % limits.axis];
  const within = (n, min, max) => Number.isInteger(n) && n >= min && n <= max;
  const tuple = (a, length) => Array.isArray(a) && a.length === length;
  const fields = (o, names) => o && typeof o === 'object' && !Array.isArray(o) &&
    Object.keys(o).length === names.length && names.every(k => Object.hasOwn(o, k));

  // A level is always valid. Fail imports before replacing any part of the working document.
  class Level {
    constructor(doc) {
      if (new TextEncoder().encode(JSON.stringify(doc)).length>limits.bytes) throw Error('场景超过 64 MiB');
      const names = ['schema', 'size', 'spawn', 'blocks'];
      if (doc && Object.hasOwn(doc,'material_pack')) names.push('material_pack');
      for (const field of ['models','lights']) if (doc && Object.hasOwn(doc,field)) names.push(field);
      if (!fields(doc, names) || doc.schema !== schema)
        throw Error('需要 peach.scene/1 的 schema、size、spawn 和 blocks 四个字段');
      if (!tuple(doc.size, 2) || !doc.size.every(n => within(n, 1, limits.axis)))
        throw Error('宽度和深度必须是 1 至 4096 的整数');
      this.size = [...doc.size];
      if (!tuple(doc.spawn, 2) || !this.contains(doc.spawn[0], 0, doc.spawn[1]))
        throw Error('出生点必须位于地图内的整数格');
      this.spawn = [...doc.spawn];
      const validated=objects.validate(doc.models,doc.lights,this.size,this.spawn);
      if (new TextEncoder().encode(JSON.stringify(validated)).length>limits.objectsBytes) throw Error('模型与灯光超过 8 MiB');
      Object.assign(this,validated);
      this.materialPack = packs.validate(doc.material_pack ?? null);
      if (!Array.isArray(doc.blocks) || doc.blocks.length > limit)
        throw Error('blocks 必须为数组，最多容纳 1048576 个方块');
      this.blocks = new Map();
      this.buckets = new Map();
      this.chunkCounts = new Map();
      this.layerCounts = new Uint32Array(limits.height);
      this.undo = [];
      this.redo = [];
      this.revision = this.serial = 0;
      doc.blocks.forEach((b, index) => {
        const prefix = 'blocks[' + index + '] ';
        if (!fields(b, ['cell', 'block']) || !tuple(b.cell, 3) || !this.contains(...b.cell))
          throw Error(prefix + '需要地图内的整数坐标和材料编号，高度为 0 至 255');
        if (!within(b.block, 1, 6)) throw Error(prefix + '材料编号必须是 1 至 6 的整数');
        const [x, y, z] = b.cell;
        if (this.at(x, y, z)) throw Error(prefix + '坐标重复 ' + b.cell);
        if (this.isSpawn(x, z)) throw Error(prefix + '占用了出生点所在列');
        this.write(key(x, y, z), b.block);
        if(this.chunkCounts.size>limits.chunks) throw Error('最多包含 8192 个非空区块，请使用分页世界');
      });
    }
    contains(x, y, z) {
      return within(x, 0, this.size[0] - 1) && within(y, 0, limits.height - 1) && within(z, 0, this.size[1] - 1);
    }
    at(x, y, z) { return this.contains(x, y, z) ? this.blocks.get(key(x, y, z)) || 0 : 0; }
    isSpawn(x, z) { return x === this.spawn[0] && z === this.spawn[1]; }
    document() {
      const blocks = [...this.blocks.keys()].sort((a,b) => a - b)
        .map(id => ({cell: cell(id), block: this.blocks.get(id)}));
      const doc = {schema, size: [...this.size], spawn: [...this.spawn], blocks};
      if (this.materialPack) doc.material_pack = packs.validate(this.materialPack);
      if (this.models.length) doc.models=structuredClone(this.models);
      if (this.lights.length) doc.lights=structuredClone(this.lights);
      return doc;
    }
    // One brush stroke (including repeated visits) occupies one step of history.
    begin() {
      this.pending ??= {before: this.revision, from: this.spawn, packFrom: this.materialPack, modelsFrom:this.models, lightsFrom:this.lights, changes: new Map()};
    }
    setObjects(models,lights) {
      const next=objects.validate(models,lights,this.size,this.spawn);
      if (JSON.stringify(next)===JSON.stringify({models:this.models,lights:this.lights})) return;
      if (new TextEncoder().encode(JSON.stringify(next)).length>limits.objectsBytes) throw Error('模型与灯光超过 8 MiB，请减少模型几何');
      this.begin(); Object.assign(this,next);
    }
    setMaterialPack(value) {
      const pack = packs.validate(value);
      if (JSON.stringify(pack) === JSON.stringify(this.materialPack)) return;
      this.begin();
      this.materialPack = pack;
    }
    write(id, value) {
      const [x,y,z]=cell(id), bucket=Math.floor(z/16)*256+Math.floor(x/16);
      const chunk=Math.floor(y/16)*65536+bucket, previous=this.blocks.get(id)||0;
      if (!!previous !== !!value) {
        const count=this.chunkCounts.get(chunk)||0;
        if(value||count>1) this.chunkCounts.set(chunk,count+(value?1:-1));
        else this.chunkCounts.delete(chunk);
        this.layerCounts[y]+=value?1:-1;
        if (value) {
          if (!this.buckets.has(bucket)) this.buckets.set(bucket,new Set());
          this.buckets.get(bucket).add(id);
        } else {
          const entries=this.buckets.get(bucket); entries.delete(id);
          if (!entries.size) this.buckets.delete(bucket);
        }
      }
      if (value) this.blocks.set(id, value);
      else this.blocks.delete(id);
    }
    // Overview work is bounded. Zoom/pan to inspect cells omitted by the budget.
    visible(bounds, accept=()=>true, budget=limits.draw) {
      const [left,top,right,bottom]=bounds;
      const x0=Math.max(0,Math.floor(left/16)),z0=Math.max(0,Math.floor(top/16));
      const x1=Math.min(255,Math.floor(right/16)),z1=Math.min(255,Math.floor(bottom/16));
      const cx=(x0+x1)/2,cz=(z0+z1)/2, candidates=[];
      for(let z=z0;z<=z1;z++) for(let x=x0;x<=x1;x++) {
        const entries=this.buckets.get(z*256+x);
        if(entries) candidates.push({entries,distance:(x-cx)**2+(z-cz)**2});
      }
      candidates.sort((a,b)=>a.distance-b.distance);
      const cells=[]; let visited=0;
      for(const {entries} of candidates) for(const id of entries) {
        if (++visited>budget*4 || cells.length>=budget) return {cells,truncated:true};
        const point=cell(id);
        if(point[0]>=left&&point[0]<=right&&point[2]>=top&&point[2]<=bottom&&accept(point)) cells.push(point);
      }
      return {cells,truncated:false};
    }
    paint(x, y, z, value) {
      if (!this.contains(x, y, z) || !within(value, 0, 6)) throw Error('超出可编辑范围');
      if (value && this.isSpawn(x, z)) throw Error('请先移开出生点');
      const prev = this.at(x, y, z);
      if (value === prev) return;
      if (!prev && this.blocks.size >= limit) throw Error('最多放置 1048576 个方块');
      const chunk=Math.floor(y/16)*65536+Math.floor(z/16)*256+Math.floor(x/16);
      if(value&&!this.chunkCounts.has(chunk)&&this.chunkCounts.size>=limits.chunks) throw Error('最多包含 8192 个非空区块，请使用分页世界');
      this.begin();
      const id = key(x, y, z);
      const first = this.pending.changes.get(id)?.[0] ?? prev;
      if (first === value) this.pending.changes.delete(id);
      else this.pending.changes.set(id, [first, value]);
      this.write(id, value);
    }
    moveSpawn(x, z) {
      if (!this.contains(x, 0, z)) throw Error('出生点超出地图');
      for (let y = 0; y < limits.height; y++) if (this.at(x, y, z)) throw Error('出生点所在列必须全部留空');
      objects.validate(this.models,this.lights,this.size,[x,z]);
      this.begin();
      this.spawn = [x, z];
    }
    commit() {
      const step = this.pending;
      this.pending = null;
      if (!step || (!step.changes.size && this.isSpawn(...step.from) &&
          JSON.stringify(step.packFrom) === JSON.stringify(this.materialPack) &&
          JSON.stringify([step.modelsFrom,step.lightsFrom]) === JSON.stringify([this.models,this.lights]))) return;
      step.after = this.revision = ++this.serial;
      step.to = this.spawn;
      step.packTo = this.materialPack;
      step.modelsTo=this.models; step.lightsTo=this.lights;
      this.undo.push(step);
      if (this.undo.length > 80) this.undo.shift();
      this.redo.length = 0;
    }
    travel(forward) {
      this.commit();
      const step = (forward ? this.redo : this.undo).pop();
      if (!step) return;
      for (const [id, pair] of step.changes) this.write(id, pair[forward ? 1 : 0]);
      this.revision = forward ? step.after : step.before;
      this.spawn = forward ? step.to : step.from;
      this.materialPack = forward ? step.packTo : step.packFrom;
      this.models=forward?step.modelsTo:step.modelsFrom;
      this.lights=forward?step.lightsTo:step.lightsFrom;
      (forward ? this.undo : this.redo).push(step);
    }
  }

  // A camera ray intersects plane y at (gx+y, gz+y). Descend each slab in depth order.
  function pick(level, gx, gz) {
    for (let y = limits.height - 1; y >= 0; y--) {
      const x = Math.floor(gx) + y, z = Math.floor(gz) + y;
      if (level.at(x + 1, y, z + 1)) return [x + 1, y, z + 1];
      const [sx, sz] = gx - Math.floor(gx) < gz - Math.floor(gz) ? [x, z + 1] : [x + 1, z];
      if (level.at(sx, y, sz)) return [sx, y, sz];
      if (level.at(x, y, z)) return [x, y, z];
    }
    const floor = [Math.floor(gx), 0, Math.floor(gz)];
    return level.contains(...floor) ? floor : null;
  }

  function demo() {
    const map = new Level({schema, size: [18, 14], spawn: [8, 2], blocks: []});
    const place = (x, z, material, y = 0) => map.paint(x, y, z, material);
    for (let x = 0; x < 18; x++) {
      const river = x < 4 ? 5 : x < 13 ? 6 : 7;
      if (x !== 8 && x !== 9) {
        for (let z = river; z < river + 2; z++) place(x, z, 5);
        if (x % 4 < 2) place(x, river + 2, 1);
      }
    }
    for (const x of [7, 10]) {
      for (let z = 5; z <= 8; z++) place(x, z, 2, 1);
      for (const z of [5, 8]) {
        place(x, z, 2);
        place(x, z, 4, 2);
      }
    }
    for (const [x, z, foliage] of [[3, 2, 6], [2, 10, 3], [14, 3, 3], [14, 11, 6]]) {
      for (let y = 0; y < 3; y++) place(x, z, 2, y);
      for (let dx = -1; dx <= 1; dx++) for (let dz = -1; dz <= 1; dz++) {
        place(x + dx, z + dz, foliage, 3);
        if (!dx || !dz) place(x + dx, z + dz, foliage, 4);
        if (dx && dz) place(x + dx, z + dz, 3);
      }
      place(x, z, foliage, 5);
    }
    for (const x of [6, 11]) {
      for (let z = 10; z < 13; z++) place(x, z, 1);
      for (let y = 1; y < 4; y++) place(x, 11, 2, y);
      place(x, 11, 4, 4);
    }
    for (let x = 5; x <= 12; x++) place(x, 11, 2, 5);
    return map.document();
  }
  return {schema, limits, materials, Level, key, cell, pick, demo};
})();
if (typeof module === 'object') module.exports = PeachScene;
