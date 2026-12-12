import { illustration, pageWindow } from './botanical.js';
import { gardenAppearance } from '../garden/seed.js';

const icon = path => `<svg aria-hidden="true" viewBox="0 0 24 24" width="19" height="19" stroke="currentColor"
  stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="${path}"/></svg>`;
const sun = icon('M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1');
const sunset = icon('M6 15a6 6 0 0 1 12 0M2 15h20M5 19h14M12 3v2M3 7l2 2m14 0 2-2');
const moon = icon('M20 16A9 9 0 0 1 9 4a9 9 0 1 0 11 12ZM17 2v6m-3-3h6');
const reset = icon('M4 9a8.3 8.3 0 1 1 1 8M4 4v5h5');
const left = icon('m15 5-7 7 7 7');
const right = icon('m9 5 7 7-7 7');
const photo = icon('M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm-2 12 5-5 4 4 3-3 6 6M17 8a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z');

function bookmarks(root,ids,at,choices) {
  const bar=root.querySelector('.rnav');
  const [back,next]=bar.querySelectorAll('button');
  back.innerHTML=left;
  next.innerHTML=right;
  if(at<0)return;
  bar.classList.add('sg-pages');
  bar.setAttribute('role','group');
  bar.setAttribute('aria-label','Memories in this walk');
  const position=document.createElement('span');
  position.className='sg-count';
  position.textContent=(at+1)+' of '+ids.length;
  root.querySelector('.rkind').append(position);
  const inner=pageWindow(ids.length,at,3);
  for (const index of pageWindow(ids.length,at)){
    const record=choices[index];
    if(record?.id!==ids[index])continue;
    const page=document.createElement('button');
    page.type='button';
    const title=record.title || 'Untitled record';
    page.setAttribute('aria-label',title);
    page.title=title;
    page.innerHTML=illustration(gardenAppearance(record.id));
    if(index===at){
      page.setAttribute('aria-current','page');
      page.disabled=true;
    }else page.dataset.read=record.id;
    if(!inner.includes(index))page.className='sg-outer';
    bar.insertBefore(page,next);
  }
}

// These controls are part of the dialog. The actual walk remains inert.
// The reader replaces this subtree on navigation, also releasing its handlers.
export function mountJournal(root,ids,at,{choices,lights,light,showLight,adjust}) {
  bookmarks(root,ids,at,choices);
  for (const button of root.querySelectorAll('[data-attachment]')){
    button.insertAdjacentHTML('afterbegin',photo);
  }
  const sheet=root.querySelector('.sheet');
  sheet.addEventListener('keydown',event=>{
    if(event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey ||
       event.target.closest('input,textarea,select,audio,video,[role="tab"]'))return;
    const step=event.key==='ArrowLeft' ? -1 : event.key==='ArrowRight' ? 1 : 0;
    if(!step || event.repeat)return;
    event.preventDefault();
    sheet.querySelector('[data-step="'+step+'"]')?.click();
  });
  const frame=document.createElement('div');
  frame.className='sg-portrait';
  frame.innerHTML=`
    <div class="sg-orbit" tabindex="0" role="group" aria-label="View flower. Drag or use the arrow keys to turn. Scroll or press plus and minus to zoom. Home resets the view."></div>
    <div class="sg-photobar">
      <button type="button" class="sg-hour"></button>
      <div class="sg-loupe" role="group" aria-label="Flower view">
        <button type="button" aria-label="Zoom out" title="Zoom out">${icon('M5 12h14')}</button>
        <button type="button" aria-label="Reset flower view" title="Reset flower view">${reset}</button>
        <button type="button" aria-label="Zoom in" title="Zoom in">${icon('M5 12h14M12 5v14')}</button>
      </div>
    </div>
    <span class="sg-gesture" aria-hidden="true">Drag to turn</span>`;
  root.append(frame);
  const zone=frame.querySelector('.sg-orbit');
  const hour=frame.querySelector('.sg-hour');
  let time=lights.indexOf(light);
  function label(){
    hour.innerHTML=[sun,sunset,moon][time]+'<span>'+lights[time]+'</span>';
    hour.title='Switch to '+lights[(time+1)%lights.length];
    hour.setAttribute('aria-label',lights[time]+'. '+hour.title);
  }
  label();
  hour.onclick=()=>{
    time=(time+1)%lights.length;
    showLight(lights[time]);
    label();
  };
  function move(params){
    frame.classList.add('sg-turned');
    adjust(params);
  }
  const [out,home,inside]=frame.querySelectorAll('.sg-loupe button');
  out.onclick=()=>move({zoom:.15});
  home.onclick=()=>move({reset:true});
  inside.onclick=()=>move({zoom:-.15});
  const keys={ArrowLeft:{turn:-.17},ArrowRight:{turn:.17},ArrowUp:{tilt:.12},
    ArrowDown:{tilt:-.12},Home:{reset:true},'+':{zoom:-.12},'=':{zoom:-.12},'-':{zoom:.12}};
  zone.onkeydown=e=>{
    if(e.altKey||e.ctrlKey||e.metaKey||!Object.hasOwn(keys,e.key))return;
    e.preventDefault();
    move(keys[e.key]);
  };
  zone.addEventListener('wheel',e=>{
    if(e.ctrlKey||e.metaKey)return;
    e.preventDefault();
    const scale=e.deltaMode===1?16:e.deltaMode===2?zone.clientHeight:1;
    move({zoom:Math.max(-.22,Math.min(.22,e.deltaY*scale*.0011))});
  },{passive:false});
  let drag;
  zone.onpointerdown=e=>{
    if(drag||e.button!==0)return;
    zone.setPointerCapture(e.pointerId);
    drag={id:e.pointerId,x:e.clientX,y:e.clientY};
  };
  zone.onpointermove=e=>{
    if(e.pointerId!==drag?.id)return;
    const span=Math.max(260,Math.min(zone.clientWidth,zone.clientHeight));
    move({turn:(drag.x-e.clientX)*2.4/span,tilt:(e.clientY-drag.y)*1.3/span});
    drag.x=e.clientX;
    drag.y=e.clientY;
  };
  zone.onpointerup=zone.onlostpointercapture=zone.onpointercancel=e=>{
    if(e.pointerId===drag?.id)drag=null;
  };
}
