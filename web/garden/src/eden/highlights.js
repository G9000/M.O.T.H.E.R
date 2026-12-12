import { markers } from './sight.js';
import { flower } from './controls.js';

// Reuse the same small set of buttons as the user moves. Titles are
// assigned as text only. They never enter the canvas or a browser URL.
export function highlights(root,{choose,highlight,listen}) {
  const buttons=new Map(),byButton=new WeakMap();
  // Delegate the events so leaving a bed releases its record references.
  function target(e){
    return byButton.get(e.target.closest('button'));
  }
  listen(root,'click',e=>choose(target(e)));
  for(const name of ['pointerover','focusin'])listen(root,name,e=>highlight(target(e)||null));
  for(const name of ['pointerout','focusout'])listen(root,name,e=>{
    const stop=target(e);
    if(stop && !buttons.get(stop)?.contains(e.relatedTarget))highlight(null);
  });
  let named=false,plants=[],width=0,height=0;
  function buttonFor(stop){
    const button=document.createElement('button');
    button.type='button';
    button.className='sg-marker';
    button.innerHTML=flower+'<span></span>';
    const title=stop.record.title||'Untitled record';
    button.querySelector('span').textContent=title;
    button.setAttribute('aria-label','Visit '+title);
    button.classList.toggle('sg-pin',!!stop.record.pinned);
    byButton.set(button,stop);
    buttons.set(stop,button);
    root.append(button);
    return button;
  }
  function draw(){
    const visible=markers(plants,width,height,named);
    for(const [stop,button] of buttons){
      if(!visible.some(p=>p.stop===stop)){
        byButton.delete(button);
        button.remove();
        buttons.delete(stop);
      }
    }
    for(const {stop,x,y} of visible){
      const b=buttons.get(stop)||buttonFor(stop);
      b.style.transform='translate('+Math.round(x-20)+'px,'+Math.round(y-70)+'px)';
      const pad=Math.min(96,width*.22);
      b.style.setProperty('--shift',Math.max(pad-x,Math.min(0,width-x-pad))+'px');
    }
  }
  return {
    update(items,w,h){
      plants=items;width=w;height=h;
      draw();
    },
    name(value){
      named=value;
      root.classList.toggle('sg-titles',named);
      draw();
    },
    hover(stop){
      for(const [s,b] of buttons)b.classList.toggle('sg-hot',stop===s);
    },
  };
}

// Capture the thumb independently of the pointer looking around.
export function joystick(element,world,listen,hideHint){
  let pointer;
  function move(e){
    if(pointer!==e.pointerId)return;
    const rect=element.getBoundingClientRect(),r=rect.width*.34;
    const x=(e.clientX-rect.left-rect.width/2)/r,y=(e.clientY-rect.top-rect.height/2)/r;
    const length=Math.hypot(x,y);
    const scale=length<.13?0:1/Math.max(1,length);
    world.stick.x=x*scale;
    world.stick.y=-y*scale;
    element.style.setProperty('--dx',world.stick.x*r+'px');
    element.style.setProperty('--dy',-world.stick.y*r+'px');
  }
  function reset(){
    pointer=undefined;
    world.stick.x=world.stick.y=0;
    element.style.removeProperty('--dx');
    element.style.removeProperty('--dy');
  }
  listen(element,'pointerdown',e=>{
    if(pointer!==undefined||e.button!==0)return;
    e.preventDefault();
    pointer=e.pointerId;
    element.setPointerCapture(pointer);
    world.stopWalking();
    move(e);
    hideHint();
  });
  listen(element,'pointermove',move);
  for(const type of ['pointerup','pointercancel','lostpointercapture'])
    listen(element,type,e=>{if(pointer===e.pointerId)reset();});
  listen(window,'blur',reset);
  for(const b of element.querySelectorAll('button'))listen(b,'click',e=>{
    if(e.detail===0)world.nudge(b.dataset.key);
  });
  return reset;
}
