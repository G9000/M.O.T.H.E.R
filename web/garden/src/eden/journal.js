const icon = path => `<svg aria-hidden="true" viewBox="0 0 24 24" width="19" height="19" stroke="currentColor"
  stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="${path}"/></svg>`;
const sun = icon('M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1');
const sunset = icon('M6 15a6 6 0 0 1 12 0M2 15h20M5 19h14M12 3v2M3 7l2 2m14 0 2-2');
const moon = icon('M20 16A9 9 0 0 1 9 4a9 9 0 1 0 11 12ZM17 2v6m-3-3h6');
const reset = icon('M4 9a8.3 8.3 0 1 1 1 8M4 4v5h5');
export function mountJournal(root,{canvas,specimen,place,lights,light,showLight,adjust,paused,pause}) {
  const frame=document.createElement('div');
  frame.className='sg-portrait';
  frame.innerHTML=`
    <div class="sg-orbit" tabindex="0" role="group"></div>
    <div class="sg-photobar">
      <button type="button" class="sg-hour"></button>
      <div class="sg-loupe" role="group" aria-label="Flower view">
        <button type="button" aria-label="Zoom out" title="Zoom out">${icon('M5 12h14')}</button>
        <button type="button" aria-label="Reset flower view" title="Reset flower view">${reset}</button>
        <button type="button" aria-label="Zoom in" title="Zoom in">${icon('M5 12h14M12 5v14')}</button>
        <button type="button" class="sg-motion"></button>
      </div>
    </div>
    <span class="sg-gesture" aria-hidden="true">Drag to turn</span>`;
  const page=root.querySelector('.rpage');
  page.querySelector('.rhead').before(frame);
  const details=document.createElement('div');
  details.className='rdetails';
  details.append(...page.querySelectorAll('.rhead > .rbyline, .rhead > .memory-tags'));
  page.querySelector('.rpanel').after(details);
  page.append(root.querySelector('.rpages'));
  canvas.inert=true;
  frame.prepend(canvas);
  const zone=frame.querySelector('.sg-orbit');
  const hour=frame.querySelector('.sg-hour');
  if (!(zone instanceof HTMLElement && hour instanceof HTMLButtonElement)) throw Error('Missing flower controls.');
  zone.setAttribute('aria-label',`${specimen}, ${place}. Drag or use the arrow keys to turn. Plus and minus zoom. Home resets the view.`);
  const motion=frame.querySelector('.sg-motion');
  if (!(motion instanceof HTMLButtonElement)) throw Error('Missing motion control.');
  const motionLabel=()=>{
    motion.title=paused?'Resume garden motion':'Pause garden motion';
    motion.setAttribute('aria-label',motion.title);
    motion.innerHTML=icon(paused?'M7 4v16l12-8Z':'M8 5v14m8-14v14');
  };
  motionLabel();
  motion.onclick=()=>{
    paused=!paused;
    pause(paused);
    motionLabel();
  };
  let time=lights.indexOf(light);
  const label=()=>{
    hour.innerHTML=[sun,sunset,moon][time]+'<span>'+lights[time]+'</span>';
    hour.title='Switch to '+lights[(time+1)%lights.length];
    hour.setAttribute('aria-label',lights[time]+'. '+hour.title);
  };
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
  const loupe=frame.querySelector('.sg-loupe');
  if (!loupe) throw Error('Missing flower zoom controls.');
  const [out,home,inside]=loupe.querySelectorAll('button');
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
