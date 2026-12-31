'use strict';
const PeachPacks = (() => {
  const builtins = typeof module === 'object' ? require('./builtin-packs.js') : PeachBuiltinPacks;
  const slots = ['matte','water','unlit','wood','stone','grass','petal','brass','target'];
  const blocks = ['grass','stone','wood','grass','brass','water','petal'];
  const fields = (o, keys) => o && typeof o === 'object' && !Array.isArray(o) &&
    Object.keys(o).length === keys.length && keys.every(k => Object.hasOwn(o,k));
  function validate(value) {
    if (value === null) return null;
    if (!fields(value,['schema','id','name','tile_size','materials']) ||
        value.schema !== 'peach.material-pack/1' || value.tile_size !== 16)
      throw Error('需要 peach.material-pack/1 的 16 × 16 材质包');
    if (typeof value.id !== 'string' || !/^[a-z0-9-]{1,48}$/.test(value.id) ||
        typeof value.name !== 'string' || !value.name.trim() || [...value.name].length > 64 ||
        [...value.name].some(c => c.codePointAt(0) < 32 || (c.codePointAt(0) >= 127 && c.codePointAt(0) <= 159)))
      throw Error('材质包 id 或名称无效');
    if (!Array.isArray(value.materials) || value.materials.length < 1 || value.materials.length > 9)
      throw Error('材质包必须包含 1 至 9 种材质');
    const seen = new Set();
    const materials = value.materials.map(m => {
      if (!fields(m,['slot','palette','top','side','bottom']) || !slots.includes(m.slot) || seen.has(m.slot))
        throw Error('材质槽位未知或重复');
      seen.add(m.slot);
      if (!Array.isArray(m.palette) || m.palette.length < 1 || m.palette.length > 16 ||
          m.palette.some(rgb => !Array.isArray(rgb) || rgb.length !== 3 || rgb.some(c => !Number.isInteger(c) || c < 0 || c > 255)))
        throw Error('调色板需要 1 至 16 个 RGB 颜色');
      for (const face of ['top','side','bottom']) {
        if (!Array.isArray(m[face]) || m[face].length !== 16 || m[face].some(row => typeof row !== 'string' ||
            !/^[0-9a-fA-F]{16}$/.test(row) || [...row].some(c => parseInt(c,16) >= m.palette.length)))
          throw Error(m.slot + ' 的 ' + face + ' 需要 16 行有效颜色索引，每行 16 个');
      }
      return {slot:m.slot,palette:m.palette.map(c => [...c]),top:[...m.top],side:[...m.side],bottom:[...m.bottom]};
    });
    const result = {schema:value.schema,id:value.id,name:value.name,tile_size:16,materials};
    if (new TextEncoder().encode(JSON.stringify(result)).length > 262144) throw Error('材质包超过 256 KiB');
    return result;
  }
  function tile(pack, block, face) {
    const m = pack?.materials.find(m => m.slot === blocks[block]);
    return m ? {palette:m.palette,rows:m[face]} : null;
  }
  return {builtins,validate,tile};
})();
if (typeof module === 'object') module.exports = PeachPacks;
