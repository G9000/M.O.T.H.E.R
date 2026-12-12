import { Raycaster, Vector2 } from 'three';
import layout from './layout.json' with { type: 'json' };
import { occluded, statueView } from './navigation.js';

const [x, z] = layout.statue;
const holdTime = 800, litTime = 2300;

// Check sightlines before testing the carved outlines. Empty gaps between
// feathers still let a tap fall through to the path.
export function statuePicker(root, camera) {
  const members = [];
  root.traverse(mesh => {
    if (mesh.isMesh && (mesh.userData.surface === 'Marble' ||
        mesh.userData.surface === 'Pearl' || mesh.name === 'Lime_Plinth')) members.push(mesh);
  });
  const ray = new Raycaster(), mouse = new Vector2(), hits = [];
  return (u, v) => {
    if (occluded(camera.position, {x,z})) return false;
    ray.setFromCamera(mouse.set(u*2-1,1-v*2),camera);
    hits.length=0;
    return members.some(mesh=>ray.intersectObject(mesh,false,hits).length>0);
  };
}

export function withinReach(p, aspect) {
  const dx=x-p.x, dz=p.z-z;
  const distance=Math.hypot(dx,dz);
  if (distance<1 || distance>statueView(aspect).z-z+.48 || dz<.2) return false;
  const facing=(dx*Math.sin(p.yaw)+dz*Math.cos(p.yaw))/distance;
  return facing>Math.cos(Math.min(.78,aspect*.58)) &&
    p.pitch>-.32 && p.pitch<Math.atan2(2.1,distance)+.36 && !occluded(p,{x,z});
}

// A gesture is owned by one key or pointer. Completing it once requires
// another deliberate press, even after the light has faded.
export function greeting(onGreet) {
  let owner=null, start=0, litAt=-Infinity;
  function advance(now) {
    if (owner!==null && now-start>=holdTime) {
      owner=null;
      litAt=now;
      onGreet();
    }
  }
  return {
    begin(source,now) {
      if (source==null || owner!==null || now-litAt<litTime) return false;
      owner=source;
      start=now;
      return true;
    },
    end(source,now) {
      if (owner!==source) return;
      advance(now);
      owner=null;
    },
    cancel() { owner=null; litAt=-Infinity; },
    frame(now) {
      advance(now);
      const held=owner===null?0:Math.max(0,(now-start)/holdTime);
      return {held, response:Math.min(1,Math.max(0,(now-litAt)/litTime))};
    },
  };
}

export function createGreeting(button, canvas, signal) {
  const activity = greeting(() => {
    button.dispatchEvent(new CustomEvent('garden:statue', {bubbles:true}));
  });
  const listen = (node,type,fn) => node.addEventListener(type,fn,{signal});
  const begin = source => !button.hidden && activity.begin(source,performance.now());
  const end = source => activity.end(source,performance.now());
  let pointer=null, keyboard=null;
  function cancel() {
    pointer=keyboard=null;
    activity.cancel();
  }
  listen(button,'pointerdown',e=>{
    if(e.button!==0 || !begin(e.pointerId))return;
    e.preventDefault();
    pointer=e.pointerId;
    button.setPointerCapture(pointer);
  });
  listen(button,'pointermove',e=>{
    if (e.pointerId!==pointer)return;
    const r=button.getBoundingClientRect();
    if(e.clientX<r.left || e.clientX>r.right || e.clientY<r.top || e.clientY>r.bottom)cancel();
  });
  listen(button,'pointerup',e=>{
    if(pointer!==e.pointerId)return;
    end(pointer);
    pointer=null;
    canvas.focus({preventScroll:true});
  });
  for(const name of ['pointercancel','lostpointercapture'])listen(button,name,e=>{
    if(e.pointerId===pointer)cancel();
  });
  listen(button,'contextmenu',e=>e.preventDefault());
  listen(button,'keydown',e=>{
    if(!['Enter',' '].includes(e.key))return;
    e.preventDefault();
    if(!e.repeat && begin(e.key))keyboard=e.key;
  });
  listen(button,'keyup',e=>{
    if(keyboard!==e.key)return;
    end(keyboard);
    keyboard=null;
  });
  listen(button,'blur',()=>{if(keyboard)cancel();});
  // Screen readers may activate a button without sending its key events.
  listen(button,'click',e=>{ if(e.detail===0 && !e.pointerType)begin('assist'); });
  listen(document,'visibilitychange',()=>{ if(document.hidden)cancel(); });

  let last=-1;
  return {
    begin,end,cancel,
    show(visible) {
      if(button.hidden===!visible)return;
      if(!visible){
        if(document.activeElement===button)canvas.focus({preventScroll:true});
        cancel();
      }
      button.hidden=!visible;
    },
    update(now,still,uniform) {
      const {held,response}=activity.frame(now);
      const lit=response<1;
      const value=lit ? (still?2:1+response) : held;
      if(value===last)return false;
      last=value;
      button.style.setProperty('--held',String(lit?1:held));
      button.toggleAttribute('data-lit',lit);
      const label=lit?'M.O.T.H.E.R · The pearl glows':'Hold to greet M.O.T.H.E.R';
      if(button.getAttribute('aria-label')!==label)button.setAttribute('aria-label',label);
      const glow=lit ? (still?1:Math.min(1,(1-response)*2.4)) : held*.56;
      uniform.set(glow,lit && !still ? Math.min(1,response*1.74) : -1);
      return true;
    },
  };
}
