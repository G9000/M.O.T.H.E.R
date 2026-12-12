import { Vector3 } from 'three';
import { pipeline } from './pipeline.js';
import { LIGHTS } from './lighting.js';
import { walker, clamp, floorAt } from './navigation.js';
import { plant, specimen, portrait } from './memories.js';
import { bloomLight } from './glow.js';
import { wildlife } from './wildlife.js';
import { petalFall } from './petals.js';
import { visiblePlants, hitPlant, focusPlant, gazePlant } from './sight.js';
import { groundPoint,route } from './route.js';

export function createWorld(canvas,{garden,signal,onPick,onMove,onSight,onHover,onTravel,onResume}) {
  const engine=pipeline(canvas,garden);
  const {scene,camera}=engine;
  const {p,step,go:arrive}=walker(),keys=new Set();
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  let watch,plot,selected,lens,drag,animation,previousTime;
  let light,gaze=null,reading=false,spread,life,petals,targetPoint,portraitView;
  const fullQuality=engine.compact ? .65 : 1;
  let fov=1.006,angle=fov,hour=0,paused=false,dirty=true,clock=0,slow=0,quality=fullQuality,lastFrame=0;
  let stalled=0, onDemand=false;
  const still=()=>reduced.matches || onDemand;
  let entrance=true;
  let plants=[],hovered=null,redraw=false,path=[],ramp=0;
  const stick={x:0,y:0};
  const options={pace:1,turn:1,reverse:false,tap:true,marks:true};
  const V=(x,y,z)=>new Vector3(x,y,z);
  const listen=(el,name,handler,options={})=>el.addEventListener(name,handler,{signal,...options});

  function remove(item) {
    item?.mesh?.removeFromParent();
    item?.mesh?.geometry.dispose();
  }
  function dispose(){
    watch?.disconnect();
    cancelAnimationFrame(animation);
    remove(plot);
    remove(spread);
    remove(lens);
    light?.dispose();
    life?.dispose();
    petals?.dispose();
    engine.dispose();
    garden.dispose();
  }
  function resize(){
    const w=canvas.clientWidth,h=canvas.clientHeight;
    if (!w || !h) return;
    const maxPixels=engine.compact ? 1550000 : 3000000;
    const ratio=Math.min(Math.max(1.28,devicePixelRatio||1),1.75,Math.sqrt(maxPixels*quality/(w*h)),1.7*quality);
    engine.resize(Math.max(1,Math.round(w*ratio)),Math.max(1,Math.round(h*ratio)),quality);
    frameSize(w,h);
    if(entrance && !reading){
      arrive('start',w/h);
      if(!selected)follow();
    }
    dirty=true;
  }
  function frameSize(w,h){
    if(!w || !h)return;
    const view=reading ? (lens?1.05:.72) : fov;
    const base=clamp(view*Math.pow(h/w,reading ? .55 : .26),view,1.39);
    angle=clamp(base*(portraitView?.scale??1),.35,1.46);
    camera.fov=angle*180/Math.PI;
    camera.aspect=w/h;
    camera.updateProjectionMatrix();
  }
  function look(origin,target){
    targetPoint=target;
    camera.position.copy(origin);
    camera.lookAt(target);
    dirty=true;
  }
  function follow(){
    const eye=V(p.x,1.64+floorAt(p.x,p.z),p.z);
    look(eye,eye.clone().add(V(Math.sin(p.yaw)*Math.cos(p.pitch),Math.sin(p.pitch),-Math.cos(p.yaw)*Math.cos(p.pitch))));
  }
  function highlight(stop){
    if(paused || selected)stop=null;
    if(hovered===stop)return;
    hovered=stop;
    canvas.classList.toggle('sg-over',!!stop);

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
    gaze=null;
    highlight(null);

    remove(spread);
    spread=null;
    portraitView=null;
    remove(lens);
    lens=selected=null;
    if(plot?.mesh)plot.mesh.visible=!options.scenery;
    follow();
  }
  function go(key){
    release();
    entrance=key==='start';
    arrive(key);
    fov=1.006;
    resize();
    clear();
  }
  function framePair(stop){
    const aim=V(...stop.center);
    aim.y-=.14;
    look(V(...stop.eye),aim);
  }
  function choose(stop){
    release();
    clear();
    selected=stop;

    framePair(stop);
  }
  function read(value){
    release();
    if(portraitView && lens)look(portraitView.eye,portraitView.aim);
    portraitView=null;
    reading=value;
    if(spread){
      remove(spread);
      spread=null;
      plot.mesh.visible=true;
      framePair(selected);
    }
    if(reading && !lens){
      spread=portrait(scene,light.material,selected);
      plot.mesh.visible=false;
      const [x,y,z]=spread.crowns[0].center;
      const aim=V(x,Math.min(spread.height,y)-.09,z);
      if(selected.appearance.stone){
        const other=V(...spread.crowns[1].center);
        aim.lerp(other,.48);
      }
      look(V(...selected.eye),aim);
    }
    if(reading){
      portraitView={eye:camera.position.clone(),aim:targetPoint.clone(),yaw:0,pitch:0,
        scale:still() ? 1 : 1.07,goal:1};
    }

    resize();
  }
  // Orbit the camera around the actual 3D specimen. Keep the original
  // inspection pose and the walker's position independent of this view.
  function adjust({turn=0,tilt=0,zoom=0,reset=false}){
    const v=portraitView;
    if(!reading || !v)return;
    v.yaw=reset ? 0 : clamp(v.yaw+turn,-1.18,1.18);
    v.goal=reset ? 1 : clamp(v.goal*Math.exp(zoom),.55,1.36);
    if(still())v.scale=v.goal;
    const delta=v.eye.clone().sub(v.aim);
    const radius=delta.length();
    const initial=Math.asin(delta.y/radius);
    v.pitch=reset ? 0 : clamp(v.pitch+tilt,.025-initial,1.23-initial);
    const bearing=Math.atan2(delta.x,delta.z)+v.yaw;
    const d=radius*Math.cos(initial+v.pitch);
    frameSize(canvas.clientWidth,canvas.clientHeight);
    look(v.aim.clone().add(V(Math.sin(bearing)*d,radius*Math.sin(initial+v.pitch),Math.cos(bearing)*d)),v.aim);
  }
  function orbit(stop,pair,turn=0){
    if (!lens || pair!==lens.pair || selected!==stop) {
      remove(lens);

      plot.mesh.visible=false;
      selected=stop;
      const angle=Math.atan2(stop.eye[0]-stop.x,stop.eye[2]-stop.z);
      lens={...specimen(scene,light.material,stop,pair),angle,pair};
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
    camera.updateMatrixWorld();
    const project=xyz=>{
      const pt=V(...xyz).project(camera);
      return {x:(pt.x+1)*width*.5,y:(1-pt.y)*height*.5,z:(pt.z+1)*.5};
    };
    plants=paused||selected||!plot||options.scenery?[]:visiblePlants([...plot.cuttings,...plot.stops],camera.position,project,width,height);
    const next=gazePlant(plants,width,height,gaze);
    if(next!==gaze){gaze=next;redraw=true;}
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
    if(options.scenery){onResume();return;}
    if(selected){onMove();return;}
    const flower=hitPlant(plants,x,y);
    if(flower){onPick(flower);return;}
    if(!options.tap)return;
    stopWalking();
    const w=canvas.clientWidth,h=canvas.clientHeight;
    const goal=groundPoint(p,x/w,y/h,angle,w/h);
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
    ramp=still()?1:Math.min(1,ramp+dt*6.5);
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
  function render(now){
    const elapsed=(now-(previousTime??now))*.001;
    const dt=Math.min(.12,Math.max(.001,elapsed));
    previousTime=now;
    if(document.hidden || canvas.closest('[hidden], [aria-hidden="true"]') || (!reading && canvas.closest('[inert]')) || !canvas.clientWidth){
      previousTime=null;
      release();return;
    }
    // Avoid piling up decorative frames on a software rasterizer. Retain
    // input, resize, lighting, focus and selection updates on demand.
    stalled=elapsed>.18 ? stalled+1 : Math.max(0,stalled-1);
    if(stalled>=3 && !onDemand){onDemand=true;dirty=true;}
    if(!paused){clock+=dt;if(!reading)update(dt);}
    const moving=keys.size||drag?.moved||path.length||stick.x||stick.y;
    if(quality<fullQuality && !moving){quality=fullQuality;resize();}
    if(!dirty&&!redraw&&(paused||still()||now-lastFrame<(reading?52:32)))return;
    if(portraitView && portraitView.scale!==portraitView.goal){
      const v=portraitView;
      const remaining=v.goal-v.scale;
      const interval=Math.min(.09,Math.max(dt,(now-lastFrame)/1000));
      v.scale=still() || Math.abs(remaining)<.001 ? v.goal : v.scale+remaining*(1-Math.exp(-13*interval));
      frameSize(canvas.clientWidth,canvas.clientHeight);
      dirty=true;
    }
    if(moving && dt>.055)slow++;
    else if(!moving)slow=0;
    const target=slow>2 && moving ? .48 : fullQuality;
    if(quality!==target){quality=target;resize();}
    const t=still()?0:clock;
    if(dirty)refreshSight();
    life.update(t,hour,reading||!!lens);
    petals.mesh.visible=!still()&&!selected&&!reading;
    const mode=reading?'reading':selected?'selected':hovered?'hover':gaze?'gaze':'none';
    light.update(camera,t,spread||selected||hovered||gaze,mode,lens,plants,canvas.height);
    const focus=selected?camera.position.distanceTo(targetPoint):0;
    engine.draw(t,hour,focus,dirty,lens?.mesh||spread?.mesh||(plot?.mesh?.visible?plot.mesh:null));
    dirty=redraw=false;
    lastFrame=now;
  }
  function frame(now) {
    render(now);
    animation=requestAnimationFrame(frame);
  }
  try {
    light=bloomLight(scene,engine.uniforms);
    life=wildlife(scene,camera);
    petals=petalFall(scene,engine.uniforms);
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
        const speed=options.turn*clamp(angle/canvas.clientHeight,.001,.0022)*2.7;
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
    listen(reduced,'change',()=>{dirty=true;});
    listen(canvas,'webglcontextrestored',()=>{engine.restore();stalled=0;onDemand=false;dirty=true;});
    animation=requestAnimationFrame(frame);
  } catch(error){dispose();throw error;}
  return {keys,go,clear,choose,orbit,dispose,highlight,stick,stopWalking,release,
    firstFrame(){render(performance.now());},
    configure(settings){
      Object.assign(options,settings);
      if('scenery' in settings){
        release();
        if(plot?.mesh)plot.mesh.visible=!options.scenery;
      }
      if(!options.marks)highlight(null);
      dirty=true;
    },
    cutting(id){return plot.cuttings.find(s=>s.record.id===id);},
    showLight(light){hour=LIGHTS.indexOf(light);dirty=true;},
    pause(value){paused=value;release();dirty=true;},
    read,adjust,
    nudge(k){keys.add(k);update(.09);keys.delete(k);},
    center(){
      const flower=hovered||gaze||focusPlant(plants,canvas.clientWidth,canvas.clientHeight);
      if(flower)onPick(flower);
      return !!flower;
    },
    plant(records){
      clear();
      plants=[];
      onSight([],canvas.clientWidth,canvas.clientHeight);
      remove(plot);
      plot=plant(scene,light.material,records);
      if(plot.mesh)plot.mesh.visible=!options.scenery;
      dirty=true;
      return plot.stops;
    },
  };
}
