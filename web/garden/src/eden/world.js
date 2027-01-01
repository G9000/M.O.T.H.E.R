import { Vector3 } from 'three';
import { pipeline } from './pipeline.js';
import { frameBudget, renderSize } from './quality.js';
import { LIGHTS } from './lighting.js';
import { walker, clamp, floorAt, outside, statueView } from './navigation.js';
import { statuePicker, withinReach } from './statue.js';
import { pollenPath } from './pollen-path.js';
import { butterflyGuide, perch, pickCutting } from './butterfly.js';
import { flightPath, landingHeight } from './wander.js';
import { plant, specimen, portrait, cuttings, walkingBowl } from './memories.js';
import { bloomLight } from './glow.js';
import { wildlife } from './wildlife.js';
import { petalFall } from './petals.js';
import { visiblePlants, hitPlant, focusPlant, gazePlant } from './sight.js';
import { groundPoint,route } from './route.js';
import { strollFrom, viewpoint } from './trails.js';

export function createWorld(canvas,{garden,signal,greeting,comparisonTop,onPick,onMove,onSight,onHover,onTravel,onResume,onLocation,onGuide,onLand,onInterrupt}) {
  const engine=pipeline(canvas,garden);
  const {scene,camera}=engine;
  const statueHit=statuePicker(garden.root,camera);
  const onStatue=(x,y)=>statueHit(x/canvas.clientWidth,y/canvas.clientHeight);
  /** @type {{x:number,y:number}|null} */
  let hoverPoint=null;
  let lastHit=-Infinity;
  const {p,step,go:arrive}=walker(),keys=new Set();
  const reduced=matchMedia('(prefers-reduced-motion: reduce)');
  let watch,plot,selected,lens,drag,animation,previousTime,pair;
  let visibility,inView=true,contextLost=false;
  let guide,flight,rest,lastPerch,stroll;
  let light,gaze=null,reading=false,spread,near,life,petals,targetPoint,portraitView;
  const budget=frameBudget(engine.compact);
  let fov=1.006,angle=fov,hour=0,paused=false,dirty=true,clock=0,lastFrame=0;
  let stalled=0, responsive=0, onDemand=false, open=false, gone=false;
  const still=()=>reduced.matches || onDemand;
  /** @type {'start'|'court'|null} */
  let landmark='start';
  let plants=[],hovered=null,redraw=false,path=[],ramp=0;
  const stick={x:0,y:0};
  const options={pace:1,turn:1,reverse:false,tap:true,marks:true,guide:false};
  const V=(x,y,z)=>new Vector3(x,y,z);
  const listen=(el,name,handler,options={})=>el.addEventListener(name,handler,{signal,...options});

  function remove(item) {
    item?.mesh?.removeFromParent();
    item?.mesh?.geometry.dispose();
  }
  function dispose(){
    gone=true;
    watch?.disconnect();
    visibility?.disconnect();
    cancelAnimationFrame(animation);
    endComparison();
    remove(plot);
    remove(spread);
    remove(near);
    remove(lens);
    light?.dispose();
    guide?.dispose();
    life?.dispose();
    petals?.dispose();
    engine.dispose();
    garden.dispose();
  }
  function resizeBuffers(w,h){
    const {width,height}=renderSize(w,h,devicePixelRatio||1,engine.compact,budget.quality);
    engine.resize(width,height,budget.quality);
    dirty=true;
  }
  function resize(){
    const w=canvas.clientWidth,h=canvas.clientHeight;
    if (contextLost || !w || !h) return;
    resizeBuffers(w,h);
    if(landmark && !reading){
      arrive(landmark,w/h);
      fov=landmark==='court' ? clamp(.68*h/w,1.006,1.16) : 1.006;
      if(!selected)follow();
    }
    frameSize(w,h);
    if(pair)frameComparison(w,h);
  }
  function frameSize(w,h){
    if(!w || !h)return;
    const view=pair ? .88 : reading ? (lens?1.05:.72) : fov;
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
    const eye=V(p.x,1.64+(floorAt(p.x,p.z) ?? 0),p.z);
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
  function endGuide(){
    flight=null;
    rest=null;
    guide?.hide();
    dirty=true;
  }
  function stopWalking(){
    if(flight){
      onInterrupt();
      return true;
    }
    if(!path.length && !stroll)return false;
    stroll=null;
    path=[];
    dirty=true;
    onTravel(null);
    return true;
  }
  function showBed(visible){
    if(plot?.mesh)plot.mesh.visible=visible;
    if(near)near.mesh.visible=visible;
  }
  // A chosen plant gains the petals of its close-up while its neighbours stay in the bed.
  function bringNear(stop){
    remove(near);
    near=stop ? portrait(scene,light.material,stop,true) : null;
    if(plot?.mesh)light.standIn(plot.mesh,near);
  }
  function release(keepFlight=false){
    if(!keepFlight || !flight)stopWalking();
    greeting.cancel();
    hoverPoint=null;
    canvas.classList.remove('sg-over-statue','sg-over-guide');
    keys.clear();
    stick.x=stick.y=ramp=0;
    drag=null;
    highlight(null);
  }
  function clear(){
    endComparison();
    gaze=null;
    highlight(null);

    remove(spread);
    spread=null;
    portraitView=null;
    remove(lens);
    lens=selected=null;
    bringNear(null);
    showBed(!options.scenery);
    follow();
  }
  function go(key){
    release();
    landmark=key==='start' || key==='court' ? key : null;
    arrive(key,canvas.clientWidth/canvas.clientHeight);
    fov=1.006;
    resize();
    clear();
  }
  function walkTrail(){
    if(stroll){stopWalking();return;}
    release();
    landmark=null;
    fov=1.006;
    const advance=strollFrom(p);
    const start=advance(still() ? 8 : 0);
    if(!still() && outside(p.x,p.z)){
      if(Math.hypot(start.x-p.x,start.z-p.z)>.045)path=route(p,start);
    }else Object.assign(p,start);
    if(!still())stroll=advance;
    resize();
    follow();
  }
  function visit(index){
    release();
    landmark=null;
    fov=1.006;
    Object.assign(p,viewpoint(index));
    resize();
    follow();
  }
  function framePair(stop){
    const aim=V(...stop.center);
    aim.y=rest ? landingHeight(stop) : aim.y-.14;
    look(V(...stop.eye),aim);
  }
  // The caption docks on the right on short screens. Slide the camera framing with it.
  const dock=(w,h)=>w>=520 && h<=510 ? Math.min(360,w*.54)+12 : 0;
  function frameVisit(w,h){
    const shift=rest && !reading && !lens && dock(w,h);
    const amount=flight?.landing ?? (selected ? 1 : 0);
    if(shift && amount)camera.setViewOffset(w,h,shift*amount*.5,-.137*h*amount,w,h);
    else if(camera.view?.enabled)camera.clearViewOffset();
  }
  function frameComparison(w,h){
    const {crowns,bearing} = pair;
    const high=Math.max(...crowns.map(c=>c.center[1]+c.radius));
    const aim = pair.album ? V(pair.x,high*.52,pair.z) :
      V(...crowns[0].center).lerp(V(...crowns[1].center),.5);
    const shift=pair.album ? dock(w,h) : 0;
    const top = shift ? 0 : Math.min(60,h*.13), bottom = shift ? h : comparisonTop();
    const margin = pair.album ? high*.56+.08 : Math.max(.49,Math.abs(crowns[0].center[1]-crowns[1].center[1])*.5+.37);
    const frame = Math.max((pair.album?1.02:.81)*h/(w-shift),margin*h/Math.max(h*.25,bottom-top));
    // Keep the eye on the path, even when a narrow screen needs a wider lens.
    const distance = Math.min(pair.album?3.9:1.65,frame/Math.tan(angle/2));
    camera.fov = 2*Math.atan(frame/distance)*180/Math.PI;
    const tilt = pair.album ? .25 : crowns.some(c=>c.stone) ? .42 : .25;
    const radius = Math.cos(tilt)*distance;
    camera.setViewOffset(w,h,shift*.5,(h-bottom-top)*.5,w,h);
    look(aim.clone().add(V(Math.sin(bearing)*radius,Math.sin(tilt)*distance,Math.cos(bearing)*radius)),aim);
  }
  function endComparison(){
    if(!pair)return;
    remove(pair);
    pair.path?.dispose();
    pair=null;
    camera.clearViewOffset();
    if(spread)spread.mesh.visible=true;
    showBed(!spread && !options.scenery);
    frameSize(canvas.clientWidth,canvas.clientHeight);
    framePair(selected);
  }
  function compare(link){
    endComparison();
    if(!link || !selected)return;
    pair=cuttings(scene,light.material,selected,link.record);
    pair.path=pollenPath(scene,pair.crowns,link.direct);
    if(spread)spread.mesh.visible=false;
    showBed(false);
    frameSize(canvas.clientWidth,canvas.clientHeight);
    frameComparison(canvas.clientWidth,canvas.clientHeight);
  }
  function gather(records){
    endComparison();
    pair=walkingBowl(scene,light.material,records);
    highlightCutting(Math.floor(records.length/2));
    if(spread)spread.mesh.visible=false;
    showBed(false);
    frameSize(canvas.clientWidth,canvas.clientHeight);
    frameComparison(canvas.clientWidth,canvas.clientHeight);
  }
  function highlightCutting(index){
    const crown=pair?.album && pair.crowns[index];
    if(!crown || pair.focus?.crowns[0]===crown)return;
    if(pair.focus && !still())guide.hop(clock);
    rest=perch(crown);
    pair.focus={crowns:[crown]};
    dirty=true;
  }
  function cuttingAt(x,y){
    return pair?.album ? pickCutting(pair.crowns,camera,canvas.clientWidth,canvas.clientHeight,x,y) : -1;
  }
  function choose(stop,guided=false){
    release();
    clear();
    selected=stop;
    rest=null;
    if(guided){
      spread=portrait(scene,light.material,stop,true);
      showBed(false);
      rest=perch(spread.crowns[0],Math.atan2(stop.eye[0]-stop.x,stop.eye[2]-stop.z));
    }else bringNear(stop);
    framePair(stop);
  }
  function read(value){
    endComparison();
    release();
    if(portraitView && lens)look(portraitView.eye,portraitView.aim);
    portraitView=null;
    reading=value;
    if(spread && !reading){
      if(!rest){
        remove(spread);
        spread=null;
        showBed(true);
      }
      framePair(selected);
    }
    if(reading && !lens){
      spread??=portrait(scene,light.material,selected);
      showBed(false);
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
        scale:still() || paused ? 1 : 1.07,goal:1};
    }

    resize();
  }
  function adjust({turn=0,tilt=0,zoom=0,reset=false}){
    const v=portraitView;
    if(!reading || !v)return;
    v.yaw=reset ? 0 : clamp(v.yaw+turn,-1.18,1.18);
    v.goal=reset ? 1 : clamp(v.goal*Math.exp(zoom),.55,1.36);
    if(still() || paused)v.scale=v.goal;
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

      showBed(false);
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
    const [x,,z]=selected.eye;
    const yaw=Math.atan2(selected.x-x,z-selected.z);
    onMove();
    Object.assign(p,{x,z,yaw,pitch:-.28});
  }

  function skipFlight(){
    if(!flight)return;
    const {leg}=flight;
    const {x,z,yaw,pitch}=leg.at(leg.duration);
    Object.assign(p,{x,z,yaw,pitch});
    flight=null;
    onLand(leg.stop);
  }
  function fly(stop,alreadyHere=false){
    release();
    landmark=null;
    fov=1.006;
    frameSize(canvas.clientWidth,canvas.clientHeight);
    const leg=flightPath(p,stop);
    if(!leg){onLand(stop);return;}
    flight={leg,time:0,origin:rest,takeoff:0,landing:0};
    rest=perch(stop.crowns[0],Math.atan2(stop.eye[0]-stop.x,stop.eye[2]-stop.z));
    if(still() || alreadyHere)skipFlight();
    else follow();
  }
  function refreshSight(){
    const width=canvas.clientWidth,height=canvas.clientHeight;
    camera.updateMatrixWorld();
    greeting.show(!flight && !paused && !selected && !reading && !options.scenery &&
      !path.length && withinReach(p,width/height));
    const project=xyz=>{
      const pt=V(...xyz).project(camera);
      return {x:(pt.x+1)*width*.5,y:(1-pt.y)*height*.5,z:(pt.z+1)*.5};
    };
    plants=flight||paused||selected||!plot||options.scenery?[]:visiblePlants([...plot.cuttings,...plot.stops],camera.position,project,width,height);
    const next=gazePlant(plants,width,height,gaze);
    if(next!==gaze){gaze=next;redraw=true;}
    if(hovered && !plants.some(p=>p.stop===hovered))highlight(null);
    onSight(options.marks?plants:[],width,height,gaze);
    if (!selected && !paused) onLocation?.(p,landmark==='start',!!stroll,still());
    if(path.length){
      const goal=path.at(-1);
      const ground=floorAt(goal.x,goal.z);
      if (ground===null) return onTravel(null);
      const target=project([goal.x,ground+.02,goal.z]);
      onTravel(target.z>0 && target.z<1?target:null);
    }
  }
  function pick(x,y,statue,guideHit){
    if(lens||paused)return;
    if(flight){stopWalking();return;}
    if(options.scenery){onResume();return;}
    if(guideHit && options.guide && !selected){onGuide();return;}
    if(selected){onMove();return;}
    if(statue && withinReach(p,camera.aspect))return;
    const flower=hitPlant(plants,x,y);
    if(flower){onPick(flower);return;}
    if(!options.tap)return;
    stopWalking();
    const w=canvas.clientWidth,h=canvas.clientHeight;
    const goal=statue ? statueView(w/h) : groundPoint(p,x/w,y/h,angle,w/h);
    if(!goal)return;
    const steps=route(p,goal);
    if(!steps.length)return;
    if(statue)steps[steps.length-1]=goal;
    path=steps;
    highlight(null);
    onMove();
    dirty=true;
  }
  function update(dt){
    const manual=stick.x||stick.y||keys.size>Number(keys.has('shift'));
    if(flight && !manual){
      flight.time+=dt*options.pace;
      if(still() || flight.time>=flight.leg.duration){skipFlight();return;}
      const {x,z,yaw,pitch,takeoff,landing}=flight.leg.at(flight.time);
      Object.assign(p,{x,z,yaw,pitch});
      Object.assign(flight,{takeoff,landing});
      follow();
      return;
    }
    if(stroll && !manual && !path.length){
      if(still()){stopWalking();return;}
      ramp=Math.min(1,ramp+dt*2.6);
      const pose=stroll(dt*options.pace*(keys.has('shift')?4.6:1.87)*ramp);
      turnToward(pose.yaw,pose.pitch,dt);
      p.x=pose.x;
      p.z=pose.z;
      follow();
      return;
    }
    if(!manual && !path.length){ramp=0;return;}
    landmark=null;
    greeting.cancel();
    hoverPoint=null;
    canvas.classList.remove('sg-over-statue');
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
        if(stroll)turnToward(Math.atan2(dx,-dz),-.09,dt);
        if(distance<=remaining){
          p.x=target.x;p.z=target.z;
          if(target.yaw!==undefined){
            landmark='court';
            resize();
          }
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
  function turnToward(yaw,pitch,dt){
    const turn=yaw-p.yaw;
    const fraction=1-Math.exp(-7*dt);
    p.yaw+=clamp(Math.atan2(Math.sin(turn),Math.cos(turn))*fraction,-dt*2.15,dt*2.15);
    p.pitch+=(pitch-p.pitch)*fraction;
  }
  function render(now){
    const elapsed=(now-(previousTime??now))*.001;
    const dt=Math.min(.12,Math.max(.001,elapsed));
    previousTime=now;
    if(!open || contextLost || (reading && !inView)){previousTime=null;return;}
    if(document.hidden || canvas.closest('[hidden], [aria-hidden="true"]') || (!reading && canvas.closest('[inert]')) || !canvas.clientWidth || !canvas.clientHeight){
      previousTime=null;
      release(true);return;
    }
    stalled=elapsed>.18 ? stalled+1 : Math.max(0,stalled-1);
    if(stalled>=3 && !onDemand){onDemand=true;dirty=true;}
    if((!paused || pair) && !still())clock+=dt;
    if(!paused && !reading)update(dt);
    if(hoverPoint && now-lastHit>=50){
      canvas.classList.toggle('sg-over-statue',onStatue(hoverPoint.x,hoverPoint.y));
      hoverPoint=null;
      lastHit=now;
    }
    if(greeting.update(now,still(),engine.uniforms.greeting.value))redraw=true;
    const moving=keys.size>Number(keys.has('shift'))||drag?.moved||flight||stroll||path.length||stick.x||stick.y;
    if(onDemand) {
      responsive=moving && elapsed<.04 ? responsive+dt : 0;
      if(responsive>.6){onDemand=false;responsive=0;dirty=true;}
    }
    const quality=budget.quality;
    budget.update(dt,moving,engine.cost());
    if(quality!==budget.quality)resizeBuffers(canvas.clientWidth,canvas.clientHeight);
    if(portraitView && portraitView.scale!==portraitView.goal){
      const v=portraitView;
      const remaining=v.goal-v.scale;
      const interval=Math.min(.09,dt);
      v.scale=still() || paused || Math.abs(remaining)<.001 ? v.goal : v.scale+remaining*(1-Math.exp(-13*interval));
      frameSize(canvas.clientWidth,canvas.clientHeight);
      dirty=true;
    }
    if(!dirty&&!redraw&&((paused&&!pair)||still()||now-lastFrame<(budget.rich ? (reading?31:15) : (reading?52:32))))return;
    const t=reduced.matches?0:clock;
    if(dirty){
      if(!pair)frameVisit(canvas.clientWidth,canvas.clientHeight);
      refreshSight();
    }
    life.update(t,hour,reading||!!lens||!!pair?.album);
    const invited=options.guide && landmark==='start' && !selected && !path.length;
    if(!reading && !lens && !options.scenery && ((!paused && (invited || flight || rest)) || pair?.album))
      guide.update(t,hour,canvas.height,pair?.album ? {x:pair.x,z:pair.z,yaw:0} : p,flight,rest);
    else guide.hide();
    petals.mesh.visible=!still()&&!selected&&!reading;
    const arriving=flight?.landing ? flight.leg.stop : null;
    const amount=arriving ? flight.landing : 1;
    const mode=pair?'comparison':reading?'reading':spread||arriving?'visiting':selected?'selected':hovered?'hover':gaze?'gaze':'none';
    pair?.path?.update(t);
    light.update(camera,t,pair?.focus||pair||spread||selected||arriving||hovered||gaze,mode,lens,plants,canvas.height,amount);
    const focus=arriving ? camera.position.distanceTo(V(arriving.x,landingHeight(arriving),arriving.z)) :
      selected ? camera.position.distanceTo(targetPoint) : 0;
    engine.draw(t,hour,focus,dirty,pair?.mesh||lens?.mesh||spread?.mesh||(plot?.mesh?.visible?plot.mesh:null),amount);
    // A still WebKit canvas can present the previous stop until the next frame.
    redraw=engine.pending || (reduced.matches && rest!==lastPerch);
    lastPerch=rest;
    dirty=false;
    lastFrame=now;
  }
  function frame(now) {
    render(now);
    animation=requestAnimationFrame(frame);
  }
  try {
    light=bloomLight(scene,engine.uniforms);
    life=wildlife(scene,camera);
    guide=butterflyGuide(scene,camera);
    petals=petalFall(scene,engine.uniforms);
    go('start');
    watch=new ResizeObserver(resize);
    watch.observe(canvas);
    visibility=new IntersectionObserver(entries=>{
      inView=entries[entries.length-1].isIntersecting;
      if(inView)dirty=true;
    });
    visibility.observe(canvas);
    listen(canvas,'pointerdown',e=>{
      if(paused || drag || e.button!==0)return;
      canvas.focus({preventScroll:true});
      canvas.setPointerCapture(e.pointerId);
      hoverPoint=null;
      const guideHit=guide.hit(e.offsetX,e.offsetY,canvas.clientWidth,canvas.clientHeight);
      const statue=!flight && !selected && !options.scenery && !guideHit && !hitPlant(plants,e.offsetX,e.offsetY) && onStatue(e.offsetX,e.offsetY);
      if(statue)greeting.begin(e.pointerId);
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:false,statue,guideHit};
    });
    listen(canvas,'pointermove',e=>{
      if(!drag && !paused && !selected && !path.length && e.pointerType!=='touch'){
        const nearGuide=guide.hit(e.offsetX,e.offsetY,canvas.clientWidth,canvas.clientHeight);
        canvas.classList.toggle('sg-over-guide',nearGuide);
        highlight(nearGuide?null:hitPlant(plants,e.offsetX,e.offsetY));
        hoverPoint=nearGuide || options.scenery || hovered ? null : {x:e.offsetX,y:e.offsetY};
        if(!hoverPoint)canvas.classList.remove('sg-over-statue');
        return;
      }
      if(drag?.id!==e.pointerId)return;
      const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
      if(!drag.moved && Math.hypot(dx,dy)<(e.pointerType==='touch'?9:4))return;
      greeting.cancel();
      canvas.classList.remove('sg-over-statue');
      stopWalking();
      highlight(null);
      if(lens)orbit(selected,lens.pair,-dx*.014*options.turn);
      else {
        landmark=null;
        leaveFlower();
        const speed=options.turn*clamp(angle/canvas.clientHeight,.001,.0022)*2.7;
        p.yaw-=dx*speed;
        p.pitch=clamp(p.pitch+dy*speed*(options.reverse?-1:1),-1.42,1.42);
        follow();
      }
      drag={id:e.pointerId,x:e.clientX,y:e.clientY,moved:true};
    });
    listen(canvas,'pointerleave',()=>{hoverPoint=null;highlight(null);canvas.classList.remove('sg-over-statue','sg-over-guide');});
    listen(canvas,'contextmenu',e=>{if(drag?.statue)e.preventDefault();});
    for(const name of ['pointerup','pointercancel','lostpointercapture'])
      listen(canvas,name,e=>{
        if(drag?.id!==e.pointerId)return;
        const tap=!drag.moved && name==='pointerup';
        const {statue,guideHit}=drag;
        if(statue){
          if(tap)greeting.end(e.pointerId);
          else greeting.cancel();
        }
        drag=null;
        if(tap)pick(e.offsetX,e.offsetY,statue,guideHit);
      });
    listen(canvas,'wheel',e=>{
      if(paused || selected || e.ctrlKey)return;
      e.preventDefault();
      landmark=null;
      greeting.cancel();
      const scale=e.deltaMode===1?16:e.deltaMode===2?canvas.clientHeight:1;
      fov=clamp(fov+e.deltaY*scale*.00085,.55,1.16);
      resize();
    },{passive:false});
    listen(window,'blur',()=>release(true));
    listen(reduced,'change',()=>{dirty=true;});
    listen(canvas,'webglcontextlost',()=>{contextLost=true;engine.loseContext();});
    listen(canvas,'webglcontextrestored',()=>{
      contextLost=false;
      stalled=responsive=0;
      onDemand=false;
      resize();
    });
    animation=requestAnimationFrame(frame);
  } catch(error){dispose();throw error;}
  return {keys,go,walkTrail,visit,clear,choose,compare,orbit,dispose,highlight,stick,stopWalking,release,
    fly,skipFlight,endGuide,gather,highlightCutting,cuttingAt,
    async firstFrame(){
      await engine.prepare();
      if(gone)return;
      open=dirty=true;
      render(performance.now());
    },
    configure(settings){
      Object.assign(options,settings);
      if('scenery' in settings){
        if(!stroll)release();
        showBed(!options.scenery);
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
