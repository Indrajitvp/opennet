// OpenNet's surveyed footprints are projected into local east/north/up metres.
// MapLibre owns the shared canvas, context and frame loop.
window.opennetBuildings3d = function (geo, center, theme, onFailure, { buildingTop, plainClasses, patterns, patternCanvas }) {
  const T = window.THREE;
  if (!geo.features.some(f => f.properties.kind === "building")) return null;
  const origin = maplibregl.MercatorCoordinate.fromLngLat(center);
  const scale = origin.meterInMercatorCoordinateUnits();
  const model = new T.Matrix4().makeScale(scale, -scale, scale);
  model.setPosition(origin.x, origin.y, origin.z);
  const camera = new T.Camera(), scene = new T.Scene();
  const sun = new T.DirectionalLight("white", 1.6);
  sun.position.set(-1, 1, 2);
  scene.add(new T.AmbientLight("white", 1.65), sun);
  const batches = new Map();
  let tiles = patterns(theme), selected = null, renderer, map, failed = false;

  // Each material is submitted once. Ranges retain feature IDs so tinting a
  // building touches its colours without allocating another mesh or texture.
  function batch(key) {
    if (!batches.has(key)) batches.set(key, { key, positions: [], uvs: [], normals: [], ranges: [] });
    return batches.get(key);
  }
  function triangle(key, id, tone, points, uvs, normals) {
    const b = batch(key);
    const start = b.positions.length / 3;
    let last = b.ranges[b.ranges.length - 1];
    if (!last || last.id !== id || last.tone !== tone) {
      last = { id, tone, start, count: 0 };
      b.ranges.push(last);
    }
    last.count += 3;
    const face = normals ? null : new T.Vector3().subVectors(points[1], points[0])
      .cross(new T.Vector3().subVectors(points[2], points[0])).normalize();
    points.forEach((p, i) => {
      const n = normals ? normals[i] : face;
      b.positions.push(p.x,p.y,p.z);
      b.normals.push(n.x,n.y,n.z);
      b.uvs.push(...(uvs ? uvs[i] : [p.x / 12, p.y / 12]));
    });
  }
  const at = (p, z) => new T.Vector3(p.x, p.y, z);
  function wall(key, id, tone, a, b, bottom, top, rows) {
    const u = a.distanceTo(b) / 7;
    const p = [at(a,bottom),at(b,bottom),at(b,top),at(a,top)];
    triangle(key,id,tone,[p[0],p[1],p[2]],[[0,0],[u,0],[u,rows]]);
    triangle(key,id,tone,[p[0],p[2],p[3]],[[0,0],[u,rows],[0,rows]]);
  }

  function localRing(coords, hole) {
    const points = coords.slice(0,-1).map(ll => {
      const m = maplibregl.MercatorCoordinate.fromLngLat(ll);
      return new T.Vector2((m.x-origin.x)/scale,(origin.y-m.y)/scale);
    }).filter((p,i,a)=>!i || !p.equals(a[i-1]));
    const area = points.reduce((sum,p,i) => sum+p.cross(points[(i+1)%points.length]),0);
    if ((area < 0) !== hole) points.reverse();
    return points;
  }

  // Use three.js's hole-aware cap triangulation. Keep the actual perimeter
  // separately for windows, parapets and roof heights along courtyard edges.
  function caps(rings) {
    const shape = new T.Shape(rings[0]);
    shape.holes = rings.slice(1).map(r => new T.Path(r));
    const g = new T.ExtrudeGeometry(shape, { depth: 1, bevelEnabled: false });
    const pos = g.attributes.position, result = [];
    for (let i=0; i<g.groups[0].count; i+=3) {
      if (pos.getZ(i)===1 && pos.getZ(i+1)===1 && pos.getZ(i+2)===1) {
        result.push([0,1,2].map(k => new T.Vector2(pos.getX(i+k),pos.getY(i+k))));
      }
    }
    g.dispose();
    return result;
  }
  const midpoint = (a,b) => a.clone().lerp(b,0.5);
  const centreOf = pts => pts.reduce((c,p)=>c.add(p),new T.Vector2()).divideScalar(pts.length);
  function clearance(p,rings) {
    let nearest = Infinity;
    for (const ring of rings) for (let i=0;i<ring.length;i++) {
      const a=ring[i], edge=ring[(i+1)%ring.length].clone().sub(a);
      const t=Math.max(0,Math.min(1,p.clone().sub(a).dot(edge)/(edge.lengthSq()||1)));
      nearest=Math.min(nearest,p.distanceTo(edge.multiplyScalar(t).add(a)));
    }
    return nearest;
  }
  function insideTriangle(p,[a,b,c]) {
    const cross=(u,v)=>v.clone().sub(u).cross(p.clone().sub(u));
    return cross(a,b)>=0 && cross(b,c)>=0 && cross(c,a)>=0;
  }
  function roofAnchor(rings,faces) {
    const average=centreOf(rings[0]);
    const candidates=faces.map(centreOf);
    if (faces.some(f=>insideTriangle(average,f))) candidates.push(average);
    return candidates.reduce((best,p)=>{
      const r=clearance(p,rings);
      return r>best.r ? {p,r} : best;
    },{p:average,r:0});
  }
  function hipRoof(key,id,rings,faces,z) {
    const rise = p => z+Math.min(3,clearance(p,rings)*0.4);
    // A four-cornered wing has two hips and a ridge between the short ends.
    const ring=rings[0];
    if (rings.length===1 && ring.length===4 && ring.every((a,i)=>{
      const b=ring[(i+1)%4], c=ring[(i+2)%4];
      return b.clone().sub(a).cross(c.clone().sub(b))>0;
    })) {
      let [a,b,c,d]=ring;
      if (a.distanceTo(b)>b.distanceTo(c)) [a,b,c,d]=[b,c,d,a];
      const left=midpoint(a,b), right=midpoint(d,c), length=left.distanceTo(right);
      const fraction=Math.min(0.5,(a.distanceTo(b)+c.distanceTo(d))/(4*(length||1)));
      const l=left.clone().lerp(right,fraction), r=right.clone().lerp(left,fraction);
      const vertices=[at(a,z),at(b,z),at(c,z),at(d,z),at(l,rise(l)),at(r,rise(r))];
      for(const f of [[0,1,4],[1,2,5],[1,5,4],[2,3,5],[3,0,4],[3,4,5]])
        triangle(key,id,"white",f.map(i=>vertices[i]));
    } else {
      // Shared midpoint elevations keep adjacent slopes continuous around
      // concave wings and holes. Every exterior eave stays at its survey edge.
      for (const f of faces) {
        const c=centreOf(f), peak=at(c,rise(c));
        for(let i=0;i<3;i++){
          const a=f[i],b=f[(i+1)%3],m=midpoint(a,b),ridge=at(m,rise(m));
          triangle(key,id,"white",[at(a,rise(a)),ridge,peak]);
          triangle(key,id,"white",[ridge,at(b,rise(b)),peak]);
        }
      }
    }
    return rise;
  }
  function parapet(id,a,b,z) {
    const edge=b.clone().sub(a);
    const inward=new T.Vector2(-edge.y,edge.x).normalize().multiplyScalar(0.24);
    const innerA=a.clone().add(inward), innerB=b.clone().add(inward);
    const h=z+0.36;
    wall("solid",id,"sill",a,b,z,h,1);
    wall("solid",id,"sill",innerB,innerA,z,h,1);
    triangle("solid",id,"sill",[at(a,h),at(b,h),at(innerB,h)]);
    triangle("solid",id,"sill",[at(a,h),at(innerB,h),at(innerA,h)]);
  }

  function addPrimitive(g,id,tone) {
    const pos=g.attributes.position,norm=g.attributes.normal,idx=g.index;
    for(let i=0;i<(idx?idx.count:pos.count);i+=3){
      const indices=[0,1,2].map(k=>idx?idx.getX(i+k):i+k);
      triangle("solid",id,tone,indices.map(k=>new T.Vector3().fromBufferAttribute(pos,k)),null,
        indices.map(k=>new T.Vector3().fromBufferAttribute(norm,k)));
    }
    g.dispose();
  }
  function details(p,id,anchor,z) {
    const {p:c,r}=anchor;
    if (r<0.2) return;
    function block(offsetX,offsetY,size,height,tone,base=z) {
      const g=new T.BoxGeometry(size,size,height);
      addPrimitive(g.translate(c.x+offsetX,c.y+offsetY,base+height/2),id,tone);
    }
    if (p.roof_detail==="tower") {
      let base=z;
      for (const [w,h] of [[7,3],[5.5,3],[4,3],[2.4,2.5]]) {
        block(0,0,Math.min(1,r/5)*w,h,"extra.tower",base); base+=h;
      }
    } else if (p.roof_detail==="skylight" || p.roof_detail==="canopy-nw") {
      const offset=p.roof_detail==="canopy-nw"?r*0.25:0;
      block(-offset,offset,Math.min(r*0.8,10),0.8,"extra.sky");
    } else if (p.roof_detail==="lightwell") {
      for(const dx of [-1,1]) for(const dy of [-1,1])
        block(dx*r*0.45,dy*r*0.45,r*0.32,0.09,"extra.well");
    }
    if (Array.isArray(p.dome) && p.dome[0]>0) {
      const [diameter,col]=p.dome;
      const g=new T.SphereGeometry(diameter/2,20,8,0,2*Math.PI,0,Math.PI/2);
      g.rotateX(Math.PI/2).scale(1,1,0.85).translate(c.x,c.y,z);
      addPrimitive(g,id,"extra."+ (["navy","grey"].includes(col)?col:"white"));
    }
  }
  function build(f) {
    const p=f.properties, canopy=p.kind==="roof", plain=plainClasses.includes(p.class);
    const top=canopy ? Number(p.height??6.5) : buildingTop(p);
    const base=canopy ? Number(p.base??6) : 0;
    const roof="p-roof-"+String(p.roof||"CONC").toLowerCase();
    const texture=tiles[roof]?roof:"p-roof-conc";
    const hip=!plain && !canopy && ["TILE","TILEAGED"].includes(p.roof);
    const wallTop=plain||canopy?top:Math.max(0,Number(p.height??((p.levels??1)*3.5)));
    const floors=Math.max(1,Number(p.levels)||Math.round(wallTop/3.5));
    const tone=canopy?"sill":plain?(p.class==="tier"?"stone":p.class):"white";
    const solid=canopy && p.class!=="rib"?"membrane":"solid";
    const polys=f.geometry.type==="MultiPolygon"?f.geometry.coordinates:[f.geometry.coordinates];
    let largest=null;
    for (const poly of polys) {
      const rings=poly.map((r,i)=>localRing(r,i>0));
      if(rings[0].length<3) continue;
      const faces=caps(rings);
      for(const ring of rings) for(let i=0;i<ring.length;i++) {
        const a=ring[i],b=ring[(i+1)%ring.length];
        wall(plain||canopy?solid:"p-wall",p.id,tone,a,b,base,wallTop,floors/2);
        if(!plain&&!canopy){
          wall("solid",p.id,"wallLine",a,b,wallTop,top,1);
          if(!hip) parapet(p.id,a,b,top);
        }
      }
      let elevation=()=>top;
      if(hip) elevation=hipRoof(texture,p.id,rings,faces,top);
      else for(const f of faces) triangle(plain||canopy?solid:texture,p.id,tone,f.map(v=>at(v,top)));
      if((p.roof_detail||p.dome)&&faces.length){
        const area=faces.reduce((sum,[a,b,c])=>sum+Math.abs(b.clone().sub(a).cross(c.clone().sub(a))),0);
        if(!largest||area>largest.area) largest={rings,faces,area,elevation};
      }
    }
    if(largest) {
      const anchor=roofAnchor(largest.rings,largest.faces);
      details(p,p.id,anchor,largest.elevation(anchor.p));
    }
  }

  function recolor(b, oldId, all) {
    const colors=b.geometry.attributes.color, color=new T.Color();
    for(const r of b.ranges){
      if(!all && r.id!==oldId && r.id!==selected) continue;
      const shade=r.tone.startsWith("extra.")?theme.a.extra[r.tone.slice(6)]:theme.a[r.tone];
      color.set(shade||"white");
      if(selected!=null && r.id===selected) color.lerp(new T.Color(theme.primary),0.75);
      for(let i=r.start;i<r.start+r.count;i++) colors.setXYZ(i,color.r,color.g,color.b);
    }
    colors.needsUpdate=true;
  }
  function finish(b) {
    const g=b.geometry=new T.BufferGeometry();
    g.setAttribute("position",new T.Float32BufferAttribute(b.positions,3));
    g.setAttribute("normal",new T.Float32BufferAttribute(b.normals,3));
    g.setAttribute("uv",new T.Float32BufferAttribute(b.uvs,2));
    g.setAttribute("color",new T.BufferAttribute(new Float32Array(b.positions.length),3));
    b.positions=b.normals=b.uvs=null;
    const translucent=b.key==="membrane";
    const material=b.material=new T.MeshLambertMaterial({ vertexColors:true, side:T.DoubleSide,
      transparent:translucent, opacity:translucent?0.3:1, depthWrite:!translucent });
    if(tiles[b.key]){
      const tex=new T.CanvasTexture(patternCanvas(tiles[b.key]));
      tex.colorSpace=T.SRGBColorSpace; tex.wrapS=tex.wrapT=T.RepeatWrapping;
      material.map=tex;
    }
    recolor(b,null,true);
    scene.add(new T.Mesh(g,material));
  }

  function fail() {
    if (failed) return;
    failed=true;
    queueMicrotask(onFailure);
  }
  return {
    id:"opennet-buildings-3d", type:"custom", minzoom:16, renderingMode:"3d",
    onAdd(owner,gl) {
      map=owner;
      try {
        for(const f of geo.features) if(["building","roof"].includes(f.properties.kind)) build(f);
        for(const b of batches.values()) finish(b);
        if(!batches.size) throw new Error("Empty campus mesh");
        renderer=new T.WebGLRenderer({canvas:map.getCanvas(),context:gl});
        renderer.autoClear=false;
        renderer.debug.onShaderError=fail;
      } catch { fail(); }
    },
    render(gl,args) {
      if(failed||map.getZoom()<this.minzoom||gl.isContextLost()) return;
      try {
        camera.projectionMatrix.fromArray(args.defaultProjectionData.mainMatrix).multiply(model);
        renderer.resetState();
        renderer.setViewport(0,0,gl.drawingBufferWidth,gl.drawingBufferHeight);
        renderer.render(scene,camera);
      } catch { fail(); }
    },
    setTheme(next) {
      theme=next;
      tiles=patterns(theme);
      for(const b of batches.values()){
        if(!b.material) continue;
        if(b.material.map){
          b.material.map.image=patternCanvas(tiles[b.key]);
          b.material.map.needsUpdate=true;
        }
        if(b.key==="membrane") b.material.opacity=theme.dark?0.14:0.3;
        recolor(b,null,true);
      }
    },
    highlight(id) {
      if(selected===id) return;
      const old=selected;selected=id;
      for(const b of batches.values()) if(b.geometry) recolor(b,old,false);
      map?.triggerRepaint();
    },
    onRemove() {
      for(const b of batches.values()){
        b.geometry?.dispose(); b.material?.map?.dispose(); b.material?.dispose();
      }
      batches.clear(); renderer?.dispose(); scene.clear();
    },
  };
};
