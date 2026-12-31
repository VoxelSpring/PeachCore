'use strict';
const {Level, schema, cell, pick, materials, demo, limits} = PeachScene;
const $ = id => document.getElementById(id);
const canvas = $('canvas'), ctx = canvas.getContext('2d');
const palette = [
  ['#a0c6ac', '#5a8e7b', '#3f6d63'], ['#c2d0cc', '#8ca2a0', '#617c80'],
  ['#f0b880', '#bc754e', '#884d38'], ['#a7d96d', '#62aa64', '#397958'],
  ['#ffdb77', '#e9a640', '#b16a27'], ['#7ddbe1', '#39aebe', '#217d96'],
  ['#ffbdb6', '#f28f88', '#d3626b']
];
let level, name, saved, selected, hover, gesture, timer;
let layer = 0, tool = 'select', material = 2, iso = true, space = false;
let width, height, base, ox, oy, scale = 1, pending = false;
let shownPack;
const tileCache = new WeakMap();
const tools = [...document.querySelectorAll('[data-tool]')];
const hints = {
  select:'点击选择方块，按 Delete 删除', paint:'点击叠放方块，俯视图可连续绘制',
  erase:'点击擦除方块，俯视图可连续擦除', spawn:'点击空地放置出生点', pan:'拖动画布，按 F 适应视图'
};
function notice(text) {
  clearTimeout(timer);
  $('notice').textContent = text;
  $('notice').hidden = false;
  timer = setTimeout(() => $('notice').hidden = true, 3200);
}
function dirty() { return level.revision !== saved; }
function load(doc, filename) {
  const next = new Level(doc);
  if (level && dirty() && !confirm('当前修改尚未导出，仍要打开新关卡吗？')) return;
  level = next;
  name = filename;
  saved = layer = 0;
  selected = hover = null;
  $('create').close();
  setTool('select');
  fit();
}
function coord([x,y,z]) { return 'X ' + x + '  Y ' + y + '  Z ' + z; }
function update() {
  updateObjects();
  updatePack();
  $('name').textContent = name + (dirty() ? ' ·' : '');
  $('name').classList.toggle('dirty', dirty());
  $('undo').disabled = !level.undo.length;
  $('redo').disabled = !level.redo.length;
  $('size').textContent = level.size.join(' × ') + ' m';
  $('blocks').textContent = level.blocks.size;
  $('origin').textContent = level.spawn.join(', ') + ' +Z';
  $('layer').textContent = 'Y = ' + layer;
  $('up').disabled = layer === limits.height - 1;
  $('down').disabled = layer === 0;
  const count = level.layerCounts[layer];
  $('count').textContent = count + ' 块';
  const block = selected && level.at(...selected);
  $('selection').textContent = selected ? coord(selected) + '  ·  ' + materials[block] : '点选方块或空地';
  $('delete').disabled = !block;
  $('replace').disabled = !selected || block === material;
  $('replace').textContent = block ? '替换材质' : '放置方块';
  $('iso').setAttribute('aria-pressed', iso);
  $('plan').setAttribute('aria-pressed', !iso);
  for (const el of tools) el.setAttribute('aria-pressed', el.dataset.tool === tool);
  for (const el of $('materials').children) el.setAttribute('aria-pressed', Number(el.value) === material);
  $('hint').textContent = hints[tool];
  schedule();
}
function setTool(next) {
  tool = next;
  canvas.style.cursor = tool === 'pan' ? 'grab' : tool === 'select' ? 'default' : 'crosshair';
  update();
}
function setLayer(y) {
  if (y < 0 || y >= limits.height) return;
  layer = y;
  if (selected) selected[1] = y;
  hover = null;
  view(false);
}
function view(next) {
  if (iso !== next) { iso = next; fit(); }
  update();
}
function fit() {
  [width, height] = [canvas.clientWidth, canvas.clientHeight];
  const ratio = Math.min(2, devicePixelRatio || 1);
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  const [w,d] = level.size;
  const mobile = matchMedia('(max-width:740px), (max-height:450px)').matches;
  const left = mobile ? 12 : 96, right = mobile ? 12 : 36;
  const top = mobile ? 66 : 64, bottom = mobile ? 90 : 70;
  const cx = (width + left - right) / 2, cy = (height + top - bottom) / 2;
  scale = 1;
  let min = 0;
  if (iso) for (let y=limits.height-1;y>=0;y--) if(level.layerCounts[y]) { min=-y-1; break; }
  const span = iso ? [(w+d), (w+d)/2 + .4 - min] : [w,d];
  base = Math.min(120, (width-left-right)/span[0], (height-top-bottom)/span[1]);
  ox = cx - (iso ? (w-d)/2 : w/2) * base;
  oy = cy - (span[1]/2 + min) * base;
  hover = null;
  schedule();
}
function zoom(mult, x = width/2, y = height/2) {
  const next = Math.max(.2, Math.min(192/base, scale * mult));
  ox = x + (ox-x)*next/scale;
  oy = y + (oy-y)*next/scale;
  scale = next;
  schedule();
}
function schedule() {
  if (!pending) { pending = true; requestAnimationFrame(draw); }
}
function poly(points, fill, stroke, line = 1) {
  ctx.beginPath();
  for (const [x,y] of points) ctx.lineTo(x, y);
  ctx.closePath();
  if (fill) { ctx.fillStyle = fill; ctx.fill(); }
  if (stroke) { ctx.strokeStyle = stroke; ctx.lineWidth = line; ctx.stroke(); }
}
function rect(x,y,s) {
  return iso ? [[x,y],[x+s,y+s/2],[x,y+s],[x-s,y+s/2]] : [[x,y],[x+s,y],[x+s,y+s],[x,y+s]];
}
function tileImage(block, face) {
  const pack = level.materialPack;
  if (!pack) return null;
  if (!tileCache.has(pack)) tileCache.set(pack,new Map());
  const cache = tileCache.get(pack), key = block + '/' + face;
  if (cache.has(key)) return cache.get(key);
  const tile = PeachPacks.tile(pack,block,face);
  if (!tile) return null;
  const image = document.createElement('canvas');
  image.width = image.height = 16;
  const c = image.getContext('2d');
  tile.rows.forEach((row,y) => [...row].forEach((v,x) => {
    c.fillStyle = 'rgb(' + tile.palette[parseInt(v,16)].join(',') + ')';
    c.fillRect(x,y,1,1);
  }));
  cache.set(key,image);
  return image;
}
function texturedFace(points, block, face, shade) {
  const image = tileImage(block,face);
  if (!image) return;
  const [a,b,,d] = points;
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.transform((b[0]-a[0])/16,(b[1]-a[1])/16,(d[0]-a[0])/16,(d[1]-a[1])/16,a[0],a[1]);
  if (face === 'top') { ctx.translate(0,16); ctx.scale(1,-1); }
  ctx.drawImage(image,0,0);
  if (shade) { ctx.fillStyle = 'rgba(12,28,30,' + shade + ')'; ctx.fillRect(0,0,16,16); }
  ctx.restore();
}
function updatePack() {
  if (shownPack === level.materialPack) return;
  shownPack = level.materialPack;
  const selector = $('pack');
  selector.replaceChildren(new Option('原始外观',''));
  let match = '';
  for (const pack of PeachPacks.builtins) {
    selector.add(new Option(pack.name,pack.id));
    if (JSON.stringify(pack) === JSON.stringify(shownPack)) match = pack.id;
  }
  if (shownPack && !match) { selector.add(new Option(shownPack.name + ' · 自定义','custom')); match = 'custom'; }
  selector.value = match;
  $('export-pack').disabled = !shownPack;
  for (let i = 1; i < materials.length; i++) {
    const button = $('materials').children[i-1];
    if (!button) continue;
    const tile = tileImage(i,'top');
    if (tile) {
      const c = document.createElement('canvas'); c.width = c.height = 16; c.className = 'swatch';
      c.getContext('2d').drawImage(tile,0,0);
      button.replaceChildren(c,document.createTextNode(materials[i]));
    } else {
      const [top,left,right] = palette[i];
      button.innerHTML = '<svg viewBox="0 0 36 36" aria-hidden="true"><path fill="'+top+'" d="M2 10 18 2 34 10 18 18Z"/><path fill="'+left+'" d="M2 10 18 18V34L2 26Z"/><path fill="'+right+'" d="M18 18 34 10V26L18 34Z"/></svg>' + materials[i];
    }
  }
}
function at(x,y,z,s) {
  return iso ? [ox+(x-z)*s,oy+((x+z)/2-y)*s] : [ox+x*s,oy+z*s];
}
function axes() {
  const mobile = matchMedia('(max-width:740px), (max-height:450px)').matches;
  const x = mobile ? 47 : 62, y = height - (mobile ? 115 : 55);
  ctx.save();
  ctx.translate(x,y);
  ctx.font = 'bold 12px Consolas, monospace';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  function axis(label,color,dx,dy) {
    ctx.fillStyle = ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.beginPath(); ctx.moveTo(0,0); ctx.lineTo(dx,dy); ctx.stroke();
    ctx.fillText(label,dx*1.55,dy*1.55);
  }
  if (iso) axis('+Y','#d2efa0',0,-19);
  axis('+X','#ffad85',20,iso ? 10 : 0);
  axis('+Z','#80dbf1',iso ? -20 : 0,iso ? 10 : 18);
  ctx.restore();
}
function flag(s) {
  const [x,z] = level.spawn;
  const [a,b] = at(x+.5,0,z+.5,s);
  const h = Math.max(26, Math.min(76, s*2));
  ctx.fillStyle = '#3f3328';
  ctx.fillRect(a-1,b-h,2,h);
  const v = [[a,b-h],[a+h*.56,b-h*.83],[a,b-h*.64]];
  poly(v,'#ff8256','#fff2dc',1.5);
}
function cube(x, z, y, block, s) {
  const [a,b] = at(x, block ? y+1 : 0,z,s);
  if (a+s < 0 || a-s > width || b+2*s < 0 || b > height) return;
  const colors = palette[block];
  const grid = $('grid').checked && s >= 6 ? '#112d2f38' : null;
  if (iso) {
    const h = (block ? 1 : .38)*s;
    for (const dir of [-1,1]) {
      if (block ? level.at(x+(dir===1),y,z+(dir===-1)) : dir===1 ? x+1 < level.size[0] : z+1 < level.size[1]) continue;
      const l = a+dir*s, t = b+s/2;
      const color = colors[dir===1 ? 2 : 1];
      const side = [[l,t],[a,b+s],[a,b+s+h],[l,t+h]];
      poly(side,color,color,.6);
      texturedFace(side,block,'side',dir===1 ? .24 : .1);
    }
    if (block && level.at(x,y+1,z)) return;
  }
  const face = rect(a,b,s);
  poly(face,colors[0],grid || colors[0],grid ? 1 : .65);
  texturedFace(face,block,'top',0);
  if (grid) poly(face,null,grid,1);
  if (block === 5 && s > 8 && !tileImage(block,'top')) {
    const mid = a+(iso ? 0 : .5*s);
    ctx.fillStyle = '#d6ffffb0';
    ctx.fillRect(mid-s*.25,b+s*.38,s*.42,s*.045);
    ctx.fillRect(mid,b+s*.6,s*.23,s*.045);
  }
  if (!block && level.isSpawn(x,z)) {
    poly(face,'#ff966e','#91422e',1.5);
    const arrow = [[.5,.86],[.2,.25],[.5,.38],[.8,.25]];
    poly(arrow.map(([dx,dz])=>at(x+dx,0,z+dz,s)),'#522d23');
  }
}
function draw() {
  pending = false;
  const s = base*scale;
  $('fit').textContent = Math.round(scale*100) + '%';
  $('position').textContent = hover ? coord(hover) : 'X —  Y ' + layer + '  Z —';
  ctx.clearRect(0,0,width,height);
  ctx.lineJoin = 'round';
  const [w,d] = level.size;
  poly([[0,0],[w,0],[w,d],[0,d]].map(([x,z])=>at(x,0,z,s)),palette[0][0],palette[0][2]);
  const bounds = planeBounds(s,0), expanded=iso?planeBounds(s,limits.height):bounds;
  const visibleBounds=[Math.min(bounds[0],expanded[0]),Math.min(bounds[1],expanded[1]),Math.max(bounds[2],expanded[2]),Math.max(bounds[3],expanded[3])];
  if($('grid').checked) {
    const step=Math.max(1,2**Math.ceil(Math.log2(8/s)));
    ctx.beginPath(); ctx.strokeStyle='#112d2f38'; ctx.lineWidth=1;
    const line=(a,b)=>{ctx.moveTo(...at(a[0],0,a[1],s));ctx.lineTo(...at(b[0],0,b[1],s));};
    for(let x=Math.max(0,Math.ceil(bounds[0]/step)*step);x<=Math.min(w,bounds[2]);x+=step) line([x,0],[x,d]);
    for(let z=Math.max(0,Math.ceil(bounds[1]/step)*step);z<=Math.min(d,bounds[3]);z+=step) line([0,z],[w,z]);
    ctx.stroke();
  }
  if(!iso) cube(level.spawn[0],level.spawn[1],0,0,s);
  const visible=level.visible(visibleBounds,point=>{
    if(!iso && point[1]!==layer && level.at(point[0],layer,point[2])) return false;
    const [a,b]=at(point[0],iso?point[1]+1:0,point[2],s);
    return a+s>=0&&a-s<=width&&b+2*s>=0&&b<=height;
  });
  const voxels = visible.cells;
  $('hint').textContent=visible.truncated?'当前视图已达显示预算；放大或平移查看局部，导出保留全部方块':hints[tool];
  if (iso) {
    voxels.sort(([x,y,z],[i,j,k]) => (x+z)-(i+k) || y-j);
    // Soft contact on the ground plane. Never darken the next column's top.
    for (const [x,y,z] of voxels) if (y === 0 && s >= 8) {
      const [a,b] = at(x,y,z,s);
      poly(rect(a+s*.2,b+s*.1,s),'#163f3940');
    }
  } else voxels.sort((a,b) => a[1]-b[1]);
  const triangles=modelTriangles(s).sort((a,b)=>a.depth-b.depth);
  let triangleIndex=0;
  for (const [x,y,z] of voxels) {
    while(triangleIndex<triangles.length && triangles[triangleIndex].depth<=x+z) drawModel(triangles[triangleIndex++],s);
    if (!iso && y !== layer && level.at(x,layer,z)) continue;
    ctx.globalAlpha = iso || y === layer ? 1 : .24;
    cube(x,z,y,level.at(x,y,z),s);
  }
  ctx.globalAlpha = 1;
  while(triangleIndex<triangles.length) drawModel(triangles[triangleIndex++],s);
  drawLights(s);
  if (iso) flag(s);
  for (const point of [selected,hover]) if (point && (iso || point[1] === layer)) {
    const [x,y,z] = point;
    const face = rect(...at(x,y+Number(!!level.at(...point)),z,s),s);
    poly(face,null,'#1a3135',4);
    poly(face,'#fff3',point === selected ? '#ff9f75' : '#fff8e9',2.5);
  }
  axes();
}
function planeBounds(s,y) {
  const points=[[0,0],[width,0],[width,height],[0,height]].map(([sx,sy])=>{
    const a=(sx-ox)/s,b=(sy-oy)/s;
    return iso?[b+a/2+y,b-a/2+y]:[a,b];
  });
  return [Math.floor(Math.min(...points.map(p=>p[0])))-2,Math.floor(Math.min(...points.map(p=>p[1])))-2,
    Math.ceil(Math.max(...points.map(p=>p[0])))+2,Math.ceil(Math.max(...points.map(p=>p[1])))+2];
}
function target(sx,sy) {
  const x = (sx-ox)/(base*scale), z = (sy-oy)/(base*scale);
  if (iso) return pick(level,z+x/2,z-x/2);
  const point = [Math.floor(x),layer,Math.floor(z)];
  return level.contains(...point) ? point : null;
}
function apply(point, action) {
  if (!point || action === 'pan') return;
  const [x,y,z] = point;
  try {
    let next = y;
    if (action === 'spawn') level.moveSpawn(x,z);
    else if (action === 'erase') level.paint(x,y,z,0);
    else if (action === 'paint' || action === 'replace') {
      if (action === 'paint' && iso && level.at(...point)) next++;
      level.paint(x,next,z,material);
    }
    selected = [x,next,z];
    layer = next;
  } catch (err) { notice(err.message); }
}
function finish() {
  gesture = null;
  level.commit();
  update();
}
canvas.onpointerdown = e => {
  if (gesture || !e.isPrimary) return;
  canvas.setPointerCapture(e.pointerId);
  const action = space || e.button === 1 ? 'pan' : e.button === 2 ? 'erase' : tool;
  hover = target(e.offsetX,e.offsetY);
  gesture = {id:e.pointerId,action,x:e.offsetX,y:e.offsetY,last:hover};
  apply(hover,action);
  schedule();
};
canvas.onpointermove = e => {
  if (!e.isPrimary || (gesture && e.pointerId !== gesture.id)) return;
  hover = target(e.offsetX,e.offsetY);
  if (gesture?.action === 'pan') {
    ox += e.offsetX-gesture.x;
    oy += e.offsetY-gesture.y;
    gesture.x = e.offsetX;
    gesture.y = e.offsetY;
    hover = null;
  } else if (!iso && gesture && ['paint','erase'].includes(gesture.action)) {
    if (hover) {
      const [x,,z] = gesture.last || hover;
      const dx = hover[0]-x, dz = hover[2]-z;
      const n = Math.max(1,Math.abs(dx),Math.abs(dz));
      for (let i = 1; i <= n; i++) apply([x+Math.round(dx*i/n),layer,z+Math.round(dz*i/n)],gesture.action);
    }
    gesture.last = hover;
  }
  schedule();
};
canvas.onlostpointercapture = e => { if (gesture?.id === e.pointerId) finish(); };
canvas.onpointerleave = () => { hover = null; schedule(); };
canvas.oncontextmenu = e => e.preventDefault();
canvas.onwheel = e => {
  e.preventDefault();
  zoom(e.deltaY > 0 ? 1/1.15 : 1.15,e.offsetX,e.offsetY);
};
for (const el of tools) el.onclick = () => setTool(el.dataset.tool);
for (let i = 1; i < materials.length; i++) {
  const button = document.createElement('button');
  const [top,left,right] = palette[i];
  button.value = i;
  button.innerHTML = '<svg viewBox="0 0 36 36" aria-hidden="true"><path fill="'+top+'" d="M2 10 18 2 34 10 18 18Z"/><path fill="'+left+'" d="M2 10 18 18V34L2 26Z"/><path fill="'+right+'" d="M18 18 34 10V26L18 34Z"/></svg>' + materials[i];
  button.onclick = () => { material = i; setTool('paint'); };
  $('materials').append(button);
}
$('grid').onchange = schedule;
$('layer').onclick = () => view(false);
$('up').onclick = () => setLayer(layer+1);
$('down').onclick = () => setLayer(layer-1);
$('iso').onclick = () => view(true);
$('plan').onclick = () => view(false);
$('plus').onclick = () => zoom(1.25);
$('minus').onclick = () => zoom(.8);
$('fit').onclick = fit;
$('replace').onclick = () => { apply(selected,'replace'); finish(); };
$('delete').onclick = () => { apply(selected,'erase'); finish(); };
$('undo').onclick = () => { level.travel(false); update(); };
$('redo').onclick = () => { level.travel(true); update(); };
$('help').onclick = () => $('instructions').showModal();
$('new').onclick = () => $('create').showModal();
$('demo').onclick = () => load(demo(),'桃溪渡口');
$('cancel').onclick = () => $('create').close();
$('dimensions').onsubmit = e => {
  e.preventDefault();
  const size = [...new FormData(e.target).values()].map(Number);
  load({schema,size,spawn:[0,0],blocks:[]},'新关卡');
};
$('open').onclick = () => $('file').click();
$('pack').onchange = () => {
  if ($('pack').value === 'custom') return;
  level.setMaterialPack(PeachPacks.builtins.find(p => p.id === $('pack').value) || null);
  level.commit(); update();
};
$('import-pack').onclick = () => $('pack-file').click();
$('pack-file').onchange = async e => {
  const file = e.target.files[0];
  e.target.value = '';
  if (!file) return;
  try {
    if (file.size > 262144) throw Error('材质包超过 256 KiB');
    level.setMaterialPack(JSON.parse(await file.text()));
    level.commit(); update(); notice('已导入材质包');
  } catch (err) { notice('无法导入材质包 · ' + err.message); }
};
function download(value, filename) {
  const link = document.createElement('a');
  link.download = filename;
  link.href = URL.createObjectURL(new Blob([JSON.stringify(value)], {type:'application/json'}));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href),30000);
}
$('export-pack').onclick = () => { if (level.materialPack) download(level.materialPack,level.materialPack.id + '.json'); };
$('file').onchange = async e => {
  const file = e.target.files[0];
  if (!file) return;
  e.target.value = '';
  try {
    if (file.size > limits.bytes) throw Error('文件超过 64 MiB');
    load(JSON.parse(await file.text()),file.name.replace(/.json$/i,''));
  } catch (err) { notice('无法导入 · ' + (err instanceof SyntaxError ? 'JSON 语法错误' : err.message)); }
};
$('validate').onclick = () => {
  try { new Level(level.document()); notice('格式、坐标和出生点检查通过'); }
  catch (err) { notice(err.message); }
};
$('export').onclick = () => {
  level.commit();
  const doc = level.document();
  new Level(doc);
  download(doc,name + '.json');
  saved = level.revision;
  update();
};
window.onkeydown = e => {
  if (['SELECT','INPUT','TEXTAREA'].includes(e.target.tagName)) return;
  if (document.querySelector('dialog[open]') || gesture || e.altKey) return;
  const k = e.key.toLowerCase();
  const shortcut = e.ctrlKey || e.metaKey;
  const commands = shortcut ? {z:e.shiftKey ? 'redo' : 'undo',y:'redo',o:'open',s:'export'} :
    {f:'fit','[':'down',']':'up','?':'help',delete:'delete','+':'plus','-':'minus'};
  const hotkeys = {v:'select',b:'paint',e:'erase',p:'spawn',h:'pan'};
  if (Object.hasOwn(commands,k)) $(commands[k]).click();
  else if (shortcut) return;
  else if (Object.hasOwn(hotkeys,k)) setTool(hotkeys[k]);
  else if (/^[1-6]$/.test(k)) $('materials').children[Number(k)-1].click();
  else if (k === ' ' && (e.target === canvas || e.target === document.body || canvas.matches(':hover'))) space = true;
  else if (e.target === canvas && k.startsWith('arrow')) {
    if (iso) view(false);
    const [x,,z] = hover || selected || [level.spawn[0],layer,level.spawn[1]];
    const next = [x+(k==='arrowright')-(k==='arrowleft'),layer,z+(k==='arrowdown')-(k==='arrowup')];
    if (level.contains(...next)) hover = next;
    schedule();
  } else if (e.target === canvas && k === 'enter') { apply(hover,tool); finish(); }
  else return;
  e.preventDefault();
};
window.onkeyup = e => { if (e.key === ' ') space = false; };
window.onblur = () => { space = false; if (gesture) finish(); };
window.onbeforeunload = e => { if (dirty()) { e.preventDefault(); e.returnValue = true; } };
bindObjectEditor();
load(demo(),'桃溪渡口');
new ResizeObserver(fit).observe(canvas);
