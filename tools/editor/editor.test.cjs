'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const {Level, demo, schema, pick, key, cell} = require('./scene.js');
const fixture = require('./demo.json');
const packs = require('./packs.js');
const objects = require('./objects.js');
const objectFixture = require('./objects-demo.json');

test('models and lights survive export, undo, redo and failed edits', () => {
  const map=new Level(fixture);
  map.setObjects(objectFixture.models,objectFixture.lights); map.commit();
  const expanded=map.document();
  assert.deepEqual(new Level(expanded).document(),expanded);
  map.travel(false); assert.deepEqual(map.document(),fixture);
  map.travel(true); assert.deepEqual(map.document(),expanded);
  const model=structuredClone(map.models[0]); model.position[0]=-10;
  assert.throws(()=>map.setObjects([model],map.lights));
  assert.deepEqual(map.document(),expanded);
  assert.throws(()=>new Level({...expanded,lights:[...map.lights,...map.lights]}));
  const broken=structuredClone(expanded); broken.models[0].triangles[0][0]=999999;
  assert.throws(()=>new Level(broken));
  assert.throws(()=>new Level({...expanded,models:null}));
  map.setObjects([],[]); map.commit(); assert.deepEqual(map.document(),fixture);
});

test('OBJ geometry import normalizes units, supports relative indices and rejects bad meshes', () => {
  const mesh=objects.fromObj('v 0 0 0\nv 2 0 0\nv 2 2 0\nv 0 2 0\nf -4 -3 -2 -1');
  assert.equal(mesh.triangles.length,2);
  assert.deepEqual(mesh.vertices[0],[-.5,0,0]);
  assert.deepEqual(mesh.vertices[2],[.5,1,0]);
  for(const text of ['','v 0 0 0\nf 1 2 3','v NaN 1 2','v 0 0 0\nf 0 0 0']) assert.throws(()=>objects.fromObj(text));
});

const empty = () => ({schema, size:[4,5], spawn:[0,0], blocks:[]});

test('offline sample exports the same scene as the runtime fixture', () => {
  assert.deepEqual(demo(), fixture);
  const map = new Level(fixture);
  assert.deepEqual(map.document(), fixture);
  assert.deepEqual(new Level({...fixture, blocks:[...fixture.blocks].reverse()}).document(), fixture);
  assert.deepEqual([...new Set(fixture.blocks.map(b => b.block))].sort(), [1,2,3,4,5,6]);
  const [x,z] = fixture.spawn;
  for (let i = z; i < fixture.size[1]; i++) assert.equal(map.at(x,0,i), 0);
});

test('reject malformed schemas, dimensions, coordinates, palette and collisions', () => {
  const b = {cell:[2,1,4], block:3};
  for (const patch of [
    {schema:'peach.scene/2'}, {extra:1}, {spawn:[0,5]}, {spawn:[1]}, {spawn:[-1,0]},
    {size:[0,1]}, {size:[1,129]}, {size:[1,1.5]}, {size:[1,2,3]}, {blocks:{}},
    {blocks:[b,b]}, {blocks:[{...b, extra:42}]}, {blocks:[null]},
    ...[0,7,2.5,'1'].map(block => ({blocks:[{...b,block}]})),
    ...[[0,15,0],[1,16,0],[3,0,5],[4,0,4],[3,-1,3],[0,1,2,3]].map(cell => ({blocks:[{...b,cell}]}))
  ]) assert.throws(() => new Level({...empty(),...patch}));
});

test('full map bounds and block limit are enforced during editing and import', () => {
  const map = new Level({...empty(),size:[128,128]});
  for (let i = 1; i <= 16384; i++) {
    const xyz = [i%128,Math.floor((i-1)/128)%16,Math.floor((i-1)/2048)];
    // Keep the spawn column empty even where the top and bottom layers coincide.
    xyz[2]++;
    assert.deepEqual(cell(key(...xyz)),xyz);
    map.paint(...xyz,1);
  }
  assert.equal(map.blocks.size,16384);
  assert.throws(() => map.paint(127,15,127,1));
  map.paint(1,0,1,2);
  assert.equal(map.at(1,0,1),2);
  map.paint(1,0,1,0);
  map.paint(127,15,127,6);
  const data = map.document();
  assert.equal(new Level(data).at(127,15,127),6);
  data.blocks.push({cell:[2,1,120],block:1});
  assert.throws(() => new Level(data));
});

test('one stroke, spawn relocation, no-ops and branched redo', () => {
  const map = new Level(empty());
  map.paint(1,0,1,1);
  map.paint(1,0,1,2);
  map.paint(1,15,1,3);
  map.commit();
  const first = map.document();
  assert.throws(() => map.moveSpawn(1,1));
  assert.throws(() => map.paint(0,15,0,3));
  map.moveSpawn(2,3);
  map.paint(0,15,0,3);
  map.commit();
  const second = map.document();
  map.travel(false);
  assert.deepEqual(map.document(),first);
  map.travel(false);
  assert.deepEqual(map.document(),empty());
  map.travel(true);
  map.paint(1,0,1,4);
  map.paint(1,0,1,2);
  map.commit();
  map.travel(true);
  assert.deepEqual(map.document(),second);
  map.travel(false);
  map.paint(2,0,1,4);
  map.commit();
  assert.equal(map.redo.length,0);
  assert.equal(map.revision,3);
});

test('isometric picking resolves top, both sides, occlusion and empty ground', () => {
  const map = new Level(empty());
  assert.equal(pick(map,-.1,2),null);
  assert.deepEqual(pick(map,.5,2.5),[0,0,2]);
  map.paint(2,2,2,1);
  for (const [u,v] of [[-.5,-.5],[.25,-.25],[-.25,.25]]) {
    assert.deepEqual(pick(map,u,v), [2,2,2]);
  }
  map.paint(3,3,3,2);
  assert.deepEqual(pick(map,-.5,-.5), [3,3,3]);
});

test('offline pack mirror exactly matches the runtime assets, with distinct surface tiles', () => {
  assert.equal(packs.builtins.length,3);
  for (const pack of packs.builtins) {
    assert.deepEqual(pack,require('../../assets/material-packs/' + pack.id + '.json'));
    assert.deepEqual(packs.validate(pack),pack);
    for (let block = 1; block <= 6; block++) for (const face of ['top','side','bottom'])
      assert.equal(packs.tile(pack,block,face).rows.length,16);
    assert.notDeepEqual(packs.tile(pack,3,'top').rows,packs.tile(pack,3,'side').rows);
  }
  assert.equal(new Set(packs.builtins.map(p => JSON.stringify(p.materials))).size,3);
});

test('pack replacement, undo, redo, legacy import and custom scene roundtrip preserve world data', () => {
  const level = new Level(fixture);
  for (const pack of packs.builtins) { level.setMaterialPack(pack); level.commit(); }
  assert.equal(level.revision,3);
  assert.equal(level.materialPack.id,'candy');
  level.travel(false); assert.equal(level.materialPack.id,'ink');
  level.travel(false); assert.equal(level.materialPack.id,'classic');
  level.travel(false); assert.deepEqual(level.document(),fixture);
  level.travel(true);
  const custom = structuredClone(packs.builtins[0]);
  custom.name = '自定义青石';
  custom.materials[0].palette[0] = [200,10,90];
  level.setMaterialPack(custom); level.commit();
  assert.equal(level.redo.length,0);
  const doc = level.document();
  assert.deepEqual(new Level(doc).document(),doc);
  const {material_pack,...world} = doc;
  assert.deepEqual(world,fixture);
  custom.materials[0].palette[0][0] = 1;
  material_pack.materials[0].palette[0][0] = 2;
  assert.equal(level.materialPack.materials[0].palette[0][0],200);
  level.setMaterialPack(null);level.commit();assert.deepEqual(level.document(),fixture);
  level.travel(false); assert.equal(level.materialPack.name,'自定义青石');
});

test('bad pack imports leave the working level and history intact', () => {
  const level = new Level(fixture);
  const bad = [];
  for (const patch of [{id:'../escape'},{name:' '},{tile_size:32},{extra:true},{materials:[]}])
    bad.push({...structuredClone(packs.builtins[0]),...patch});
  for (const patch of [{slot:'sky'},{palette:[[256,0,0]]},{top:['000']},{extra:1}]) {
    const p = structuredClone(packs.builtins[0]);Object.assign(p.materials[0],patch);bad.push(p);
  }
  const duplicate = structuredClone(packs.builtins[0]);duplicate.materials[1] = duplicate.materials[0];bad.push(duplicate);
  const index = structuredClone(packs.builtins[0]);index.materials[0].top[0] = 'ffffffffffffffff';bad.push(index);
  for (const pack of bad) {
    assert.throws(() => level.setMaterialPack(pack));
    assert.throws(() => new Level({...fixture,material_pack:pack}));
    assert.deepEqual(level.document(),fixture);assert.equal(level.undo.length,0);assert.equal(level.revision,0);
  }
});

test('native engine accepts editor exports and rejects invalid documents', {skip:!process.env.PEACH_NATIVE}, () => {
  const fs = require('node:fs');
  const path = require('node:path');
  const os = require('node:os');
  const {spawnSync} = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(),'peach-editor-'));
  const engine = path.resolve(process.env.PEACH_NATIVE);
  const run = args => spawnSync(engine,args,{encoding:'utf8',cwd:dir});
  try {
    const info = run(['describe']);
    assert.equal(info.status,0,info.stderr);
    assert.equal(JSON.parse(info.stdout).schema,'peach.editor/1');
    assert.equal(JSON.parse(info.stdout).default_render_fps,120);
    assert.deepEqual(JSON.parse(info.stdout).render_fps,[60,120]);
    const extended=path.join(dir,'objects.json');
    fs.writeFileSync(extended,JSON.stringify(new Level(objectFixture).document()));
    const checkedObjects=run(['check',extended]);
    assert.equal(checkedObjects.status,0,checkedObjects.stderr);
    assert.equal(JSON.parse(checkedObjects.stdout).models,1);
    assert.equal(JSON.parse(checkedObjects.stdout).lights,1);
    const malformed=structuredClone(objectFixture); malformed.lights[0].radius=0;
    fs.writeFileSync(extended,JSON.stringify(malformed));
    assert.equal(run(['check',extended]).status,2);
    for (const old of ['join','new','bridge','inspect','replay','play']) assert.equal(run([old]).status,2);
    const scene = new Level(fixture);
    const file = path.join(dir,'scene.json');
    let faces;
    for (const pack of [null,...packs.builtins]) {
      scene.setMaterialPack(pack);scene.commit();
      fs.writeFileSync(file,JSON.stringify(scene.document()));
      const checked = run(['check',file]);
      assert.equal(checked.status,0,checked.stderr);
      const report = JSON.parse(checked.stdout);
      assert.equal(report.blocks,fixture.blocks.length);
      assert.equal(report.material_pack?.id,pack?.id);
      faces ??= report.faces;assert.equal(report.faces,faces);
    }
    const custom = structuredClone(packs.builtins[0]);
    custom.materials[0].top[0] = 'ffffffffffffffff';
    fs.writeFileSync(file,JSON.stringify({...fixture,material_pack:custom}));
    assert.equal(run(['check',file]).status,2);
    fs.writeFileSync(file,JSON.stringify({...fixture,extra:true}));
    assert.equal(run(['check',file]).status,2);
  } finally { fs.rmSync(dir,{recursive:true,force:true}); }
});
