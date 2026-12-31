// Portable scene geometry; no external paths or network resources in exports.
const PeachObjects = (() => {
  const fields = (o, names) => o && typeof o === 'object' && !Array.isArray(o) &&
    Object.keys(o).length === names.length && names.every(k => Object.hasOwn(o,k));
  const vector = (v,n=3) => Array.isArray(v) && v.length===n && v.every(Number.isFinite);
  const id = value => typeof value==='string' && /^[A-Za-z0-9_-]{1,64}$/.test(value);
  const inside = (p,size) => vector(p) && p.every((v,i)=>v>=-0.0001 && v<=[size[0],256,size[1]][i]+0.0001);
  function points(model) {
    const c=Math.cos(model.yaw),s=Math.sin(model.yaw);
    return model.vertices.map(([x,y,z])=>[
      model.position[0]+(c*x+s*z)*model.scale,
      model.position[1]+y*model.scale,
      model.position[2]+(-s*x+c*z)*model.scale
    ]);
  }
  function validate(models=[], lights=[], size, spawn) {
    if (!Array.isArray(models) || models.length>64 || !Array.isArray(lights) || lights.length>4) throw Error('最多 64 个模型和 4 盏点光源');
    let ids=new Set();
    for (const m of models) {
      if (!fields(m,['id','vertices','triangles','position','yaw','scale','color','material','solid']) || !id(m.id) || ids.has(m.id) ||
          !inside(m.position,size) || !Number.isFinite(m.yaw) || Math.abs(m.yaw)>Math.PI*2 ||
          !Number.isFinite(m.scale) || m.scale<.01 || m.scale>64 || typeof m.solid!=='boolean' ||
          !vector(m.color) || !m.color.every(c=>Number.isInteger(c)&&c>=0&&c<=255) || !Number.isInteger(m.material) || m.material<1 || m.material>6 ||
          !Array.isArray(m.vertices) || m.vertices.length<3 || m.vertices.length>16384 ||
          !m.vertices.every(v=>vector(v)&&v.every(n=>Math.abs(n)<=1024)) ||
          !Array.isArray(m.triangles) || m.triangles.length<1 || m.triangles.length>32768) throw Error('模型字段、尺寸或编号无效');
      ids.add(m.id);
      const transformed=points(m);
      if (!transformed.every(p=>inside(p,size))) throw Error('模型超出场景边界');
      for (const t of m.triangles) {
        if (!vector(t) || !t.every(i=>Number.isInteger(i)&&i>=0&&i<m.vertices.length)) throw Error('模型三角形索引无效');
        const [a,b,c]=t.map(i=>transformed[i]);
        const u=b.map((v,i)=>v-a[i]),v=c.map((n,i)=>n-a[i]);
        if (Math.hypot(u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0])<1e-10) throw Error('模型包含退化三角形');
      }
      if (m.solid) {
        const min=[0,1,2].map(i=>Math.min(...transformed.map(p=>p[i])));
        const max=[0,1,2].map(i=>Math.max(...transformed.map(p=>p[i])));
        if (min.some((v,i)=>max[i]-v<.001)) throw Error('碰撞模型必须有体积');
        if (spawn[0]+.5+.32>min[0] && spawn[0]+.5-.32<max[0] && spawn[1]+.5+.32>min[2] && spawn[1]+.5-.32<max[2] && min[1]<1.8) throw Error('碰撞模型占用了出生点');
      }
    }
    ids=new Set();
    for (const l of lights) {
      if (!fields(l,['id','position','color','intensity','radius']) || !id(l.id) || ids.has(l.id) || !inside(l.position,size) ||
          !vector(l.color) || !l.color.every(v=>v>=0&&v<=1) || !Number.isFinite(l.intensity) || l.intensity<0 || l.intensity>8 ||
          !Number.isFinite(l.radius) || l.radius<.1 || l.radius>64) throw Error('点光源字段、范围或编号无效');
      ids.add(l.id);
    }
    return structuredClone({models,lights});
  }
  function fromObj(text) {
    if (new TextEncoder().encode(text).length>262144) throw Error('OBJ 最大 256 KiB');
    const vertices=[], triangles=[];
    for (const [lineNumber,line] of text.replace(/^\uFEFF/,'').split(/\r?\n/).entries()) {
      const [kind,...items]=line.split('#')[0].trim().split(/\s+/);
      if (!kind) continue;
      if (kind==='v') {
        const p=items.map(Number);
        if (!vector(p) || p.some(n=>Math.abs(n)>1024)) throw Error('OBJ 第 '+(lineNumber+1)+' 行顶点无效');
        vertices.push(p);
      } else if (kind==='f') {
        if (items.length<3 || items.length>4) throw Error('OBJ 面需要三角形或凸四边形');
        const face=items.map(field=>{
          const raw=field.split('/')[0];
          if (!/^-?[0-9]+$/.test(raw)) throw Error('OBJ 索引无效');
          const n=Number(raw),i=n>0?n-1:vertices.length+n;
          if (!n || i<0 || i>=vertices.length) throw Error('OBJ 索引越界');
          return i;
        });
        triangles.push([face[0],face[1],face[2]]);
        if (face.length===4) triangles.push([face[0],face[2],face[3]]);
      } else if (!['vt','vn','o','g','s','mtllib','usemtl'].includes(kind)) throw Error('不支持 OBJ 指令 '+kind);
      if (vertices.length>16384 || triangles.length>32768) throw Error('OBJ 几何数量超限');
    }
    if (!vertices.length || !triangles.length) throw Error('OBJ 中没有可用三角形');
    const min=[0,1,2].map(i=>Math.min(...vertices.map(p=>p[i])));
    const max=[0,1,2].map(i=>Math.max(...vertices.map(p=>p[i])));
    const span=Math.max(...max.map((v,i)=>v-min[i]));
    if (span<=0) throw Error('OBJ 几何退化');
    return {vertices:vertices.map(p=>p.map((v,i)=>(v-(i===1?min[i]:(min[i]+max[i])/2))/span)),triangles};
  }
  function box() {
    return {vertices:[[-.5,0,-.5],[.5,0,-.5],[.5,1,-.5],[-.5,1,-.5],[-.5,0,.5],[.5,0,.5],[.5,1,.5],[-.5,1,.5]],
      triangles:[[0,2,1],[0,3,2],[4,5,6],[4,6,7],[0,1,5],[0,5,4],[3,7,6],[3,6,2],[0,4,7],[0,7,3],[1,2,6],[1,6,5]]};
  }
  return {validate,points,fromObj,box};
})();
if (typeof module === 'object') module.exports=PeachObjects;
