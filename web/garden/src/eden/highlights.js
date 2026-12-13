import { icon } from '../garden/reading-nav.js';
import { markers, markerWidth } from './sight.js';
import { illustration } from '../garden/specimen.js';
import { readingTitle, markerDetail } from '../garden/identity.js';

// Reuse the same small set of buttons as the user moves. Titles are
// assigned as text only. They never enter the canvas or a browser URL.
export function highlights(root,{choose,highlight,listen,connections}) {
  const buttons=new Map(),byButton=new WeakMap();
  function target(e){
    return byButton.get(e.target.closest('button'));
  }
  listen(root,'click',e=>choose(target(e)));
  for(const name of ['pointerover','focusin'])listen(root,name,e=>highlight(target(e)||null));
  for(const name of ['pointerout','focusout'])listen(root,name,e=>{
    const stop=target(e);
    if(stop && !buttons.get(stop)?.contains(e.relatedTarget))highlight(null);
  });
  let named=true,plants=[],width=0,height=0,hot=null,gaze=null;
  root.classList.add('sg-titles');
  function buttonFor(stop){
    const button=document.createElement('button');
    button.type='button';
    button.className='sg-marker';
    button.innerHTML='<span class="sg-seal">'+illustration(stop.appearance)+'</span>'+
      '<span class="sg-word"><strong></strong><small></small></span>'+
      '<svg class="sg-thread" width="1" height="1" aria-hidden="true"><path fill="none" stroke="currentColor"/><circle r="3.5" fill="currentColor"/></svg>';
    const title=readingTitle(stop.record), detail=markerDetail(stop.record);
    const name=button.querySelector('strong'), info=button.querySelector('small');
    if (!name || !info) throw Error('Missing Garden marker labels.');
    name.textContent=title;
    info.textContent=detail;
    const count = connections(stop.record.id);
    if (count) {
      const cue = document.createElement('span');
      cue.className = 'sg-linked';
      cue.innerHTML = icon('link');
      cue.append(String(count));
      button.append(cue);
    }
    const paths = count ? ' · ' + count + (count === 1 ? ' path' : ' paths') : '';
    button.setAttribute('aria-label','Visit '+title+' · '+detail+(stop.record.pinned?' · Pinned':'')+paths);
    button.classList.toggle('sg-pin',!!stop.record.pinned);
    byButton.set(button,stop);
    buttons.set(stop,button);
    root.append(button);
    return button;
  }
  function draw(){
    const active=hot||gaze;
    const visible=markers(plants,width,height,named,active);
    const size=markerWidth(width,named);
    for(const [stop,button] of buttons){
      if(!visible.some(p=>p.stop===stop)){
        byButton.delete(button);
        button.remove();
        buttons.delete(stop);
      }
    }
    for(const {stop,x,y,left,thread} of visible){
      const b=buttons.get(stop)||buttonFor(stop);
      b.style.width=size+'px';
      const px=Math.round(left-size/2), tip=Math.round(x)-px-1;
      b.style.transform=`translate(${px}px,${Math.round(y-thread)}px) translateY(-100%)`;
      const start=Math.max(-1,Math.min(tip,size-1));
      const corner=tip-Math.sign(tip-start)*Math.min(thread,Math.abs(tip-start));
      b.querySelector('.sg-thread path')?.setAttribute('d',`M${start} 0H${corner}L${tip} ${thread}`);
      b.querySelector('.sg-thread circle')?.setAttribute('transform',`translate(${tip} ${thread})`);
      const pad=Math.min(115,width*.3);
      b.style.setProperty('--shift',Math.max(pad-left,Math.min(0,width-left-pad))+'px');
      b.classList.toggle('sg-hot',stop===active);
    }
  }
  return {
    update(items,w,h,focused){
      plants=items;width=w;height=h;gaze=focused;
      draw();
    },
    name(value){
      named=value;
      root.classList.toggle('sg-titles',named);
      draw();
    },
    hover(stop){
      hot=stop;
      draw();
    },
  };
}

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
