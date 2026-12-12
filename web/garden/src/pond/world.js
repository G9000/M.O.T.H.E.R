import { Engine } from '@babylonjs/core/Engines/engine.js';
import { Scene } from '@babylonjs/core/scene.js';
import { FreeCamera } from '@babylonjs/core/Cameras/freeCamera.js';
import { Matrix, Vector3 } from '@babylonjs/core/Maths/math.vector.js';
import { Color4 } from '@babylonjs/core/Maths/math.color.js';
import { sunlight, LIGHTS } from './sun.js';
import { grounds } from './land.js';
import { pond } from './water.js';
import { bridge } from './bridge.js';
import { lilies } from './lilies.js';
import { canopy } from './canopy.js';
import { walker,clamp,floorAt } from './navigation.js';
import { plant, specimen } from './memories.js';

export function createWorld(canvas,{signal,onPick,onMove}) {
  const engine=new Engine(canvas,true,{stencil:false,preserveDrawingBuffer:false,disableWebGL2Support:false},false);
  const scene=new Scene(engine);
  scene.useRightHandedSystem=true;
  scene.clearColor=new Color4(.51,.8,.98,1);
  scene.skipPointerMovePicking=true;
  const camera=new FreeCamera('Eye level',new Vector3(0,1.64,11.5),scene);
  camera.maxZ=380;
  camera.minZ=.038;
  scene.activeCamera=camera;
  const {p,step,go:arrive}=walker(),keys=new Set();
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  let sun,paths,water,trees,watch,plot,selected,lens,drag;
  let fov=1.04,hour=0,paused=false,dirty=true,clock=0,slow=0,quality=1,ready=false,lastFrame=0;
  const V=(x,y,z)=>new Vector3(x,y,z);
  const listen=(el,name,handler,options={})=>el.addEventListener(name,handler,{signal,...options});

  function dispose(){
    watch?.disconnect();
    engine.stopRenderLoop();
    trees?.dispose();
    scene.dispose();
    engine.dispose();
  }
  function resize(){
    const w=canvas.clientWidth,h=canvas.clientHeight;
    if (!w || !h) return;
    const ratio=Math.min(devicePixelRatio||1,1.6,Math.sqrt(1820000*quality/(w*h)));
    engine.setSize(Math.round(w*ratio),Math.round(h*ratio));
    camera.fov=clamp(fov*Math.pow(h/w,.26),fov,1.38);
    dirty=true;
  }
  function look(origin,target){
    camera.position.copyFrom(origin);
    camera.setTarget(target);
    dirty=true;
  }
  function follow(){
    const eye=V(p.x,1.64+floorAt(p.x,p.z),p.z);
    look(eye,eye.add(V(Math.sin(p.yaw)*Math.cos(p.pitch),Math.sin(p.pitch),-Math.cos(p.yaw)*Math.cos(p.pitch))));
  }
  function clear(){
    lens?.mesh.dispose();
    lens=selected=null;
    plot?.mesh?.setEnabled(true);
    follow();
  }
  function go(key){
    arrive(key);
    fov=1.04;
    resize();
    clear();
  }
  function choose(stop){
    clear();
    selected=stop;
    const aim=V(...stop.center);
    aim.y-=.14;
    look(V(...stop.eye),aim);
  }
  function orbit(stop,pair,turn=0){
    if (!lens || pair!==lens.pair || selected!==stop) {
      lens?.mesh.dispose();
      plot.mesh?.setEnabled(false);
      selected=stop;
      const angle=Math.atan2(stop.eye[0]-stop.x,stop.eye[2]-stop.z);
      lens={...specimen(scene,sun.solid,stop,pair),angle,pair};
      lens.mesh.position.set(stop.x,stop.y,stop.z);
    }
    lens.angle+=turn;
    const aim=stop.y+lens.height*.76;
    const distance=clamp(lens.height*1.12,.67,1.34);
    look(V(stop.x+Math.sin(lens.angle)*distance,aim+.41,stop.z+Math.cos(lens.angle)*distance),V(stop.x,aim,stop.z));
  }
  function pick(x,y){
    if(lens||paused)return;
    const w=canvas.clientWidth,h=canvas.clientHeight;
    const viewport=camera.viewport.toGlobal(w,h);
    const project=xyz=>Vector3.Project(V(...xyz),Matrix.IdentityReadOnly,scene.getTransformMatrix(),viewport);
    const d=pos=>pos.z<0||pos.z>1?Infinity:Math.hypot(pos.x-x,pos.y-y);
    let best=Infinity,hit;
    for(const s of plot.stops) {
      const dist=Vector3.Distance(camera.position,V(...s.center));
      if (dist>9) continue;
      const delta=Math.min(d(project(s.center)),d(project(s.partner)));
      if (delta<best && delta<Math.max(17,h*.19/dist)) {best=delta;hit=s;}
    }
    if(hit) onPick(hit);
    else if(selected) onMove();
  }
  function update(dt){
    if(!keys.size)return;
    if(selected)onMove();
    step(dt,keys);
    follow();
  }
  function render(){
    const dt=Math.min(.24,Math.max(.001,engine.getDeltaTime()*.001));
    if (document.hidden || canvas.closest('[inert], [hidden], [aria-hidden="true"]') || !canvas.clientWidth) {
      keys.clear();drag=null;return;
    }
    if(!paused) {clock+=dt;update(dt);}
    const now=performance.now();
    if(ready&&!dirty&&quality===1&&(paused||reduced.matches||now-lastFrame<32))return;
    if (ready && dt>.066 && (keys.size||drag))slow++;
    const target=slow>1 && (keys.size||drag) ? .178 : 1;
    if (quality!==target) {
      quality=target;
      resize();
    }
    const t=reduced.matches?0:clock;
    // Babylon refreshes the current target when it evaluates the view.
    // Culling and the reflected camera both need the new view this frame.
    if(dirty)camera.getViewMatrix(true);
    sun.update(camera,t,hour);
    paths(camera,hour,dirty);
    trees.tick(t,hour);
    water(t,hour,dirty || !ready);
    scene.render();
    dirty=false;
    lastFrame=now;
  }
  try {
    sun=sunlight(scene);
    paths=grounds(scene,sun.solid);
    bridge(scene,sun.solid);
    lilies(scene,sun.solid);
    trees=canopy(scene,sun.solid);
    water=pond(scene,camera);
    go('start');
    watch=new ResizeObserver(resize);
    watch.observe(canvas);
    listen(canvas,'pointerdown',e=>{
      if(paused||!e.isPrimary||e.button!==0)return;
      canvas.focus({preventScroll:true});
      canvas.setPointerCapture(e.pointerId);
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:false};
    });
    listen(canvas,'pointermove',e=>{
      if(drag?.id!==e.pointerId)return;
      const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
      if(!drag.moved && Math.hypot(dx,dy)<4)return;
      if(lens?.pair!==undefined)orbit(selected,lens.pair,-dx*.014);
      else {
        if(selected)onMove();
        p.yaw-=dx*.004;
        p.pitch=clamp(p.pitch+dy*.004,-1.42,1.42);
        follow();
      }
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:true};
    });
    for(const name of ['pointerup','pointercancel','lostpointercapture'])
      listen(canvas,name,e=>{
        if(drag?.id!==e.pointerId)return;
        const tap=!drag.moved && name==='pointerup';
        drag=null;
        if(tap)pick(e.offsetX,e.offsetY);
      });
    listen(canvas,'wheel',e=>{
      if(paused || selected || e.ctrlKey)return;
      e.preventDefault();
      fov=clamp(fov+e.deltaY*.00085,.55,1.16);
      resize();
    },{passive:false});
    listen(window,'blur',()=>{keys.clear();drag=null;});
    listen(canvas,'webglcontextrestored',()=>{dirty=true;});
    scene.onReadyObservable.addOnce(()=>{ready=true;dirty=true;});
    engine.runRenderLoop(render);
  } catch(error){dispose();throw error;}
  return {keys,go,clear,choose,orbit,dispose,
    showLight(light){hour=LIGHTS.indexOf(light);dirty=true;},
    pause(value){paused=value;drag=null;keys.clear();dirty=true;},
    nudge(k){keys.add(k);update(.09);keys.delete(k);},
    center(){pick(canvas.clientWidth/2,canvas.clientHeight/2);},
    plant(records) {
      clear();
      plot?.mesh?.dispose();
      plot=plant(scene,sun.solid,records);
      dirty=true;
      return plot.stops;
    },
  };
}
