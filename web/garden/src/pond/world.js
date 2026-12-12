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
import { walker,clamp,floorAt,entranceZ } from './navigation.js';
import { plant, specimen } from './memories.js';
import { accent } from './accent.js';
import { visiblePlants, hitPlant, focusPlant } from './sight.js';
import { groundPoint,route } from './route.js';

export function createWorld(canvas,{signal,onPick,onMove,onSight,onHover,onTravel}) {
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
  let sun,paths,water,trees,watch,plot,selected,lens,drag,halo;
  let fov=1.04,hour=0,paused=false,dirty=true,clock=0,slow=0,quality=1,ready=false,lastFrame=0;
  let entrance=true;
  let plants=[],hovered=null,redraw=false,path=[],ramp=0;
  const stick={x:0,y:0};
  const options={pace:1,turn:1,reverse:false,tap:true,marks:true};
  const V=(x,y,z)=>new Vector3(x,y,z);
  const listen=(el,name,handler,options={})=>el.addEventListener(name,handler,{signal,...options});

  function dispose(){
    watch?.disconnect();
    engine.stopRenderLoop();
    halo?.dispose();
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
    if(entrance){
      p.z=entranceZ(w/h,camera.fov);
      if(!selected)follow();
    }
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
  function highlight(stop){
    if(paused || selected)stop=null;
    if(hovered===stop)return;
    hovered=stop;
    canvas.classList.toggle('sg-over',!!stop);
    halo.show(stop,'hover');
    onHover(stop);
    redraw=true;
  }
  function stopWalking(){
    if(!path.length)return false;
    path=[];
    onTravel(null);
    return true;
  }
  function release(){
    stopWalking();
    keys.clear();
    stick.x=stick.y=ramp=0;
    drag=null;
    highlight(null);
  }
  function clear(){
    highlight(null);
    halo.show(null);
    lens?.mesh.dispose();
    lens=selected=null;
    plot?.mesh?.setEnabled(true);
    follow();
  }
  function go(key){
    release();
    entrance=key==='start';
    arrive(key);
    fov=1.04;
    resize();
    clear();
  }
  function choose(stop){
    release();
    clear();
    selected=stop;
    halo.show(stop,'selected');
    const aim=V(...stop.center);
    aim.y-=.14;
    look(V(...stop.eye),aim);
  }
  function orbit(stop,pair,turn=0){
    if (!lens || pair!==lens.pair || selected!==stop) {
      lens?.mesh.dispose();
      halo.show(null);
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
  function leaveFlower(){
    if(!selected)return;
    // Walking continues from the current flower. Explicit close restores
    // the earlier view so browsing several records never loses your place.
    const [x,,z]=selected.eye;
    const yaw=Math.atan2(selected.x-x,z-selected.z);
    onMove();
    Object.assign(p,{x,z,yaw,pitch:-.28});
  }

  function refreshSight(){
    const width=canvas.clientWidth,height=canvas.clientHeight;
    const viewport=camera.viewport.toGlobal(width,height);
    const transform=scene.getTransformMatrix();
    const project=xyz=>Vector3.Project(V(...xyz),Matrix.IdentityReadOnly,transform,viewport);
    plants=paused||selected||!plot?[]:visiblePlants([...plot.cuttings,...plot.stops],camera.position,project,width,height);
    if(hovered && !plants.some(p=>p.stop===hovered))highlight(null);
    onSight(options.marks?plants:[],width,height);
    if(path.length){
      const goal=path.at(-1);
      const target=project([goal.x,floorAt(goal.x,goal.z)+.02,goal.z]);
      onTravel(target.z>0 && target.z<1?target:null);
    }
  }
  function pick(x,y){
    if(lens||paused)return;
    if(selected){onMove();return;}
    const flower=hitPlant(plants,x,y);
    if(flower){onPick(flower);return;}
    if(!options.tap)return;
    stopWalking();
    const w=canvas.clientWidth,h=canvas.clientHeight;
    const goal=groundPoint(p,x/w,y/h,camera.fov,w/h);
    if(!goal)return;
    const steps=route(p,goal);
    if(!steps.length)return;
    path=steps;
    highlight(null);
    onMove();
    dirty=true;
  }
  function update(dt){
    const manual=stick.x||stick.y||keys.size>Number(keys.has('shift'));
    if(!manual && !path.length){ramp=0;return;}
    entrance=false;
    if(manual)stopWalking();
    leaveFlower();
    highlight(null);
    ramp=reduced.matches?1:Math.min(1,ramp+dt*6.5);
    const pace=options.pace*(.28+.72*ramp);
    if(manual)step(dt,keys,{...stick,pace,turn:options.turn});
    else {
      let remaining=dt*pace*(keys.has('shift')?4.6:2.48);
      while(path.length && remaining>0){
        const target=path[0],dx=target.x-p.x,dz=target.z-p.z;
        const distance=Math.hypot(dx,dz);
        if(distance<=remaining){
          p.x=target.x;p.z=target.z;
          remaining-=distance;
          path.shift();
        } else {
          p.x+=dx*remaining/distance;
          p.z+=dz*remaining/distance;
          remaining=0;
        }
      }
      if(!path.length)onTravel(null);
    }
    follow();
  }
  function render(){
    const dt=Math.min(.24,Math.max(.001,engine.getDeltaTime()*.001));
    if(document.hidden || canvas.closest('[inert], [hidden], [aria-hidden="true"]') || !canvas.clientWidth){
      release();return;
    }
    if(!paused){clock+=dt;update(dt);}
    const now=performance.now();
    if(ready&&!dirty&&!redraw&&quality===1&&(paused||reduced.matches||now-lastFrame<32))return;
    const moving=keys.size||drag?.moved||path.length||stick.x||stick.y;
    if(ready && dt>.066 && moving)slow++;
    const target=slow>1 && moving ? .23 : 1;
    if(quality!==target){quality=target;resize();}
    const t=reduced.matches?0:clock;
    if(dirty)camera.getViewMatrix(true);
    sun.update(camera,t,hour);
    paths(camera,hour,dirty);
    trees.tick(t,hour);
    water(t,hour,dirty || !ready);
    scene.render();
    redraw=false;
    if(dirty)refreshSight();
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
    halo=accent(scene);
    go('start');
    watch=new ResizeObserver(resize);
    watch.observe(canvas);
    listen(canvas,'pointerdown',e=>{
      if(paused || drag || e.button!==0)return;
      canvas.focus({preventScroll:true});
      canvas.setPointerCapture(e.pointerId);
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:false};
    });
    listen(canvas,'pointermove',e=>{
      if(!drag && !paused && !selected && !path.length && e.pointerType!=='touch'){
        highlight(hitPlant(plants,e.offsetX,e.offsetY));
        return;
      }
      if(drag?.id!==e.pointerId)return;
      const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
      if(!drag.moved && Math.hypot(dx,dy)<(e.pointerType==='touch'?9:4))return;
      stopWalking();
      highlight(null);
      if(lens)orbit(selected,lens.pair,-dx*.014*options.turn);
      else {
        entrance=false;
        leaveFlower();
        const speed=options.turn*clamp(camera.fov/canvas.clientHeight,.001,.0022)*2.7;
        p.yaw-=dx*speed;
        p.pitch=clamp(p.pitch+dy*speed*(options.reverse?-1:1),-1.42,1.42);
        follow();
      }
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:true};
    });
    listen(canvas,'pointerleave',()=>highlight(null));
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
      entrance=false;
      const scale=e.deltaMode===1?16:e.deltaMode===2?canvas.clientHeight:1;
      fov=clamp(fov+e.deltaY*scale*.00085,.55,1.16);
      resize();
    },{passive:false});
    listen(window,'blur',release);
    listen(canvas,'webglcontextrestored',()=>{dirty=true;});
    scene.onReadyObservable.addOnce(()=>{ready=true;dirty=true;});
    engine.runRenderLoop(render);
  } catch(error){dispose();throw error;}
  return {keys,go,clear,choose,orbit,dispose,highlight,stick,stopWalking,release,
    configure(settings){
      Object.assign(options,settings);
      if(!options.marks)highlight(null);
      dirty=true;
    },
    cutting(id){return plot.cuttings.find(s=>s.record.id===id);},
    showLight(light){hour=LIGHTS.indexOf(light);dirty=true;},
    pause(value){paused=value;release();dirty=true;},
    nudge(k){keys.add(k);update(.09);keys.delete(k);},
    center(){
      const flower=hovered||focusPlant(plants,canvas.clientWidth,canvas.clientHeight);
      if(flower)onPick(flower);
      return !!flower;
    },
    plant(records){
      clear();
      plants=[];
      onSight([],canvas.clientWidth,canvas.clientHeight);
      plot?.mesh?.dispose();
      plot=plant(scene,sun.solid,records);
      dirty=true;
      return plot.stops;
    },
  };
}
