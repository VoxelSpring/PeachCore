'use strict';
let chosenObject='', shownObject=null;
function objectEntry() {
  const [kind,id]=chosenObject.split('/');
  return {kind,object:(kind==='model'?level.models:level.lights).find(o=>o.id===id)};
}
function updateObjects() {
  const list=$('object-list');
  list.replaceChildren(new Option('选择模型或灯光',''));
  for (const [kind,items,label] of [['model',level.models,'模型'],['light',level.lights,'光源']]) {
    for (const item of items) list.add(new Option(label+' · '+item.id,kind+'/'+item.id));
  }
  list.value=chosenObject;
  if (!list.value) chosenObject='';
  $('object-count').textContent=level.models.length+' / '+level.lights.length;
  $('add-light').disabled=level.lights.length>=4;
  $('add-model').disabled=$('import-model').disabled=level.models.length>=64;
  const {kind,object}=objectEntry();
  $('object-properties').hidden=!object;
  if (!object || object===shownObject) return;
  shownObject=object;
  const form=$('object-properties').elements;
  form.id.value=object.id;
  ['x','y','z'].forEach((key,i)=>form[key].value=Number(object.position[i].toFixed(4)));
  form.x.max=level.size[0]; form.z.max=level.size[1];
  const colors=kind==='model'?object.color:object.color.map(n=>Math.round(n*255));
  form.color.value='#'+colors.map(n=>n.toString(16).padStart(2,'0')).join('');
  $('model-properties').hidden=kind!=='model';
  $('light-properties').hidden=kind!=='light';
  if (kind==='model') {
    form.yaw.value=Number((object.yaw*180/Math.PI).toFixed(3)); form.scale.value=object.scale;
    form.material.value=object.material; form.solid.checked=object.solid;
    $('model-detail').textContent=object.vertices.length+' 顶点 · '+object.triangles.length+' 三角形';
  } else { form.intensity.value=object.intensity; form.radius.value=object.radius; }
}
function objectId(prefix,items) { let i=1; while(items.some(o=>o.id===prefix+i)) i++; return prefix+i; }
function addModel(mesh) {
  const model={id:objectId('model-',level.models),...mesh,position:[level.size[0]/2,0,level.size[1]/2],yaw:0,scale:1,color:[200,150,100],material:2,solid:false};
  level.setObjects([...level.models,model],level.lights); level.commit();
  chosenObject='model/'+model.id; shownObject=null; update();
}
function bindObjectEditor() {
  $('object-list').onchange=()=>{ chosenObject=$('object-list').value; shownObject=null; update(); };
  $('add-model').onclick=()=>{ try { addModel(PeachObjects.box()); } catch(err) { notice(err.message); } };
  $('add-light').onclick=()=>{
    const light={id:objectId('light-',level.lights),position:[level.size[0]/2,3,level.size[1]/2],color:[1,.8,.5],intensity:2,radius:5};
    try { level.setObjects(level.models,[...level.lights,light]); level.commit(); chosenObject='light/'+light.id; shownObject=null; update(); } catch(err) { notice(err.message); }
  };
  $('import-model').onclick=()=>$('model-file').click();
  $('model-file').onchange=async e=>{
    const file=e.target.files[0]; e.target.value=''; if (!file) return;
    try { if(file.size>262144) throw Error('OBJ 最大 256 KiB'); addModel(PeachObjects.fromObj(await file.text())); notice('已导入几何，法线自动生成；可调整位置、朝向和颜色'); } catch(err) { notice('无法导入模型 · '+err.message); }
  };
  $('object-properties').onsubmit=e=>{
    e.preventDefault();
    const {kind,object}=objectEntry(); if(!object) return;
    const fields=e.target.elements, next=structuredClone(object);
    next.id=fields.id.value; next.position=['x','y','z'].map(k=>Number(fields[k].value));
    next.color=[1,3,5].map(i=>parseInt(fields.color.value.slice(i,i+2),16));
    if(kind==='model') { next.yaw=Number(fields.yaw.value)*Math.PI/180; next.scale=Number(fields.scale.value); next.material=Number(fields.material.value); next.solid=fields.solid.checked; }
    else { next.color=next.color.map(n=>n/255); next.intensity=Number(fields.intensity.value); next.radius=Number(fields.radius.value); }
    try {
      level.setObjects(kind==='model'?level.models.map(o=>o===object?next:o):level.models,kind==='light'?level.lights.map(o=>o===object?next:o):level.lights);
      level.commit(); chosenObject=kind+'/'+next.id; shownObject=null; update(); notice('对象已更新');
    } catch(err) { notice(err.message); }
  };
  $('remove-object').onclick=()=>{
    const {kind,object}=objectEntry(); if(!object) return;
    level.setObjects(kind==='model'?level.models.filter(o=>o!==object):level.models,kind==='light'?level.lights.filter(o=>o!==object):level.lights);
    level.commit(); chosenObject=''; shownObject=null; update();
  };
}
function modelTriangles(s) {
  const result=[];
  for(const m of level.models) {
    const vertices=PeachObjects.points(m);
    for(const t of m.triangles) {
      if(result.length>=12000) return result;
      const points=t.map(i=>vertices[i]), projected=points.map(([x,y,z])=>at(x,iso?y:0,z,s));
      if(projected.every(([x])=>x<0)||projected.every(([x])=>x>width)||projected.every(([,y])=>y<0)||projected.every(([,y])=>y>height)) continue;
      result.push({model:m,points,depth:t.reduce((v,i)=>v+vertices[i][0]+vertices[i][2],0)/3});
    }
  }
  return result;
}
function drawModel(triangle,s) {
  const points=triangle.points.map(([x,y,z])=>at(x,iso?y:0,z,s));
  const [a,b0,c]=triangle.points, u=b0.map((v,i)=>v-a[i]),v=c.map((n,i)=>n-a[i]);
  const normal=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]],length=Math.hypot(...normal);
  const shade=.65+.35*Math.max(0,(-normal[0]*.4+normal[1]*.8+normal[2]*.3)/length);
  const [r,g,b]=triangle.model.color.map(n=>Math.round(n*shade));
  poly(points,`rgb(${r},${g},${b})`,chosenObject==='model/'+triangle.model.id?'#ffad85':'#10292b66',.7);
}
function drawLights(s) {
  for (const light of level.lights) {
    const [x,y]=at(light.position[0],iso?light.position[1]:0,light.position[2],s);
    const selected=chosenObject==='light/'+light.id;
    ctx.save(); ctx.strokeStyle=selected?'#ffad85':'#fff8e9'; ctx.fillStyle='rgb('+light.color.map(n=>Math.round(n*255)).join(',')+')'; ctx.lineWidth=2;
    ctx.beginPath(); ctx.arc(x,y,selected?8:6,0,Math.PI*2); ctx.fill(); ctx.stroke();
    if(selected) { ctx.setLineDash([5,5]); ctx.beginPath(); ctx.ellipse(x,y,light.radius*s,light.radius*s*(iso?.5:1),0,0,Math.PI*2); ctx.stroke(); }
    ctx.restore();
  }
}
