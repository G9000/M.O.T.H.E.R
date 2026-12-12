import { constellation, positionGroups } from './constellation.js';

import { arrangement, gesture } from './arrange.js';

const tau = Math.PI * 2;
function randomSequence() {
  let seed = 197;
  return () => ((seed = Math.imul(seed,1664525) + 1013904223 >>> 0) / 4294967296);
}

function dot(ctx,x,y,r,color) {
  ctx.beginPath();
  ctx.arc(x,y,r,0,tau);
  ctx.fillStyle = color;
  ctx.fill();
}
function glow(ctx,x,y,r,color) {
  const gradient = ctx.createRadialGradient(x,y,0,x,y,r);
  gradient.addColorStop(0,color);
  gradient.addColorStop(1,color.slice(0,7)+'00');
  dot(ctx,x,y,r,gradient);
}

// A pinprick globe with inclined latitude lines. Generate it once per
// colour, independent of the animation frame and the private records.
function globe(color) {
  const tile = document.createElement('canvas');
  tile.width = tile.height = 480;
  const c = tile.getContext('2d');
  if (!c) return tile;
  const rand = randomSequence();
  c.translate(240,240);
  c.rotate(-.46);
  glow(c,0,0,240,color+'99');
  dot(c,0,0,140,'#10122b');
  const fill = c.createRadialGradient(-38,-60,4,0,0,140);
  fill.addColorStop(0,color+'aa');
  fill.addColorStop(.55,color+'33');
  fill.addColorStop(.91,color+'77');
  fill.addColorStop(1,color);
  dot(c,0,0,140,fill);
  for (let j = 0; j < 45; j++) {
    const lat = (j/44-.5)*Math.PI;
    for (let i = 0; i < 96; i++) {
      const lon = i/96*tau + j*.014;
      const x = Math.cos(lat)*Math.cos(lon);
      const z = Math.cos(lat)*Math.sin(lon);
      const y = Math.sin(lat)*.95 + z*.312;
      if (z*.95-Math.sin(lat)*.312 < 0) continue;
      dot(c,140*x,140*y,.7+rand()*1.7,rand()>.6 ? '#ffffffdc' : color);
    }
  }
  for (let i=0; i<540; i++) {
    const a=rand()*tau, r=144+rand()**3*66;
    dot(c,r*Math.cos(a),r*Math.sin(a),rand()*1.5,color+'ab');
  }
  c.strokeStyle = color+'aa';
  c.lineWidth=1.7;
  c.beginPath();
  c.ellipse(0,0,221,53,0,-.62,Math.PI+.62);
  c.stroke();
  dot(c,187,28,5,'#ffffff');
  return tile;
}

function halo(color) {
  const tile=document.createElement('canvas');
  tile.width=tile.height=660;
  const c=tile.getContext('2d'), rand=randomSequence();
  if (!c) return tile;
  c.translate(330,330);
  glow(c,0,0,330,color+'37');
  c.beginPath();
  c.arc(0,0,106,0,tau);
  c.lineWidth=.9;
  c.strokeStyle=color+'55';
  c.stroke();
  for (let i=0; i<540; i++) {
    const a=rand()*tau, d=106*(.35+rand()**2*1.23);
    dot(c,d*Math.cos(a),d*Math.sin(a),rand()*1.15,color+'a6');
  }
  return tile;
}

// Stars are fixed to the viewport. Repaint this layer only on resize.
function paintStars(canvas,w,h,ratio) {
  canvas.width=Math.round(w*ratio);
  canvas.height=Math.round(h*ratio);
  const c=canvas.getContext('2d'), rand=randomSequence();
  c.scale(ratio,ratio);
  for (let i=0; i<w*h/460; i++) {
    const x=rand()*w, y=rand()*h;
    c.globalAlpha=rand()*.62+.08;
    dot(c,x,y,rand()**4*1+.32,'#bccef7');
  }
}

function segment(c,a,b,color,dashes) {
  c.lineWidth = dashes.length ? 1.1 : 1.8;
  c.strokeStyle = color;
  c.setLineDash(dashes);
  c.beginPath();
  c.moveTo(a.px,a.py);
  c.quadraticCurveTo((a.px+b.px)*.5 + (b.py-a.py)*.12,(a.py+b.py)*.5 - (b.px-a.px)*.12,b.px,b.py);
  c.stroke();
  c.setLineDash([]);
}

export function createMap(root, select) {
  const $ = s => root.querySelector(s);
  const field = $('#map-field'), layer = $('#map-nodes'), canvas = $('#map-drawing');
  const stars=$('#map-stars'), layout=arrangement();
  const undo=$('#map-undo'), restore=$('#map-reset'), labels=$('#map-labels');
  let ignoreClick;
  const ctx = canvas.getContext('2d');
  const tiles = new Map();
  const key = $('#map-key').children;
  let graph = constellation([]), active, hover, zoom=1, dx=0, dy=0, drag, queued=false;
  const fit = $('#map-fit'), wide = $('#map-wide');
  const items = () => [...graph.groups,...graph.nodes];
  const name = n => n.record?.title ?? n.label;
  function schedule() {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => { queued=false; draw(); });
  }
  function viewport() {
    const width=field.clientWidth,h=field.clientHeight;
    const top=h<500 ? 58 : 76;
    return {width,top,height:Math.max(170,h-top-52)};
  }
  function draw() {
    const w = field.clientWidth, h = field.clientHeight;
    if (!w || !h || !ctx) return;
    undo.disabled=!layout.canUndo;
    restore.disabled=!layout.changed;
    $('#map-hint').hidden=layout.changed;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    if (canvas.width !== Math.round(w*ratio) || canvas.height !== Math.round(h*ratio)) {
      canvas.width = Math.round(w*ratio);
      canvas.height = Math.round(h*ratio);
      paintStars(stars,w,h,ratio);
    }
    const c = ctx;
    c.setTransform(ratio,0,0,ratio,0,0);
    c.clearRect(0,0,w,h);
    if (!graph.nodes.length) return;
    const {top,height}=viewport();
    positionGroups(graph.groups,w,height);
    layout.place(graph,w,height);
    const focus = drag?.point ?? hover ?? active;
    const near = new Set([focus,focus?.group,...(focus?.members ?? [])]);
    for (const {a,b} of graph.links) {
      if (focus && (focus===a || focus===a.group)) near.add(b);
      if (focus && (focus===b || focus===b.group)) near.add(a);
    }
    const points=items();
    for (const p of points) {
      p.px = (p.left-w/2)*zoom+w/2+dx;
      p.py = (p.top-height/2)*zoom+height/2+top+dy;
      p.r = p.size*Math.sqrt(zoom)*(drag?.action.moved && p===drag.point ? 1.12 : 1);
      p.dim = focus && !near.has(p);
      p.el.style.left = p.px+'px';
      p.el.style.top = p.py+'px';
      p.el.style.setProperty('--size',Math.max(p.record ? 24 : 32,p.r*2.2)+'px');
      p.el.classList.toggle('dim',!!p.dim);
      p.el.setAttribute('aria-pressed',String(active===p));
    }
    for (const g of graph.groups) {
      const color = g.color;
      c.globalAlpha = g.dim ? .36 : 1;
      if (!tiles.has(color)) tiles.set(color,{orb:globe(color),halo:halo(color)});
      const radius=g.r*7;
      c.drawImage(tiles.get(color).halo,g.px-radius,g.py-radius,2*radius,2*radius);
    }
    for (const n of graph.nodes) {
      c.globalAlpha = n.dim ? .2 : 1;
      segment(c,n,n.group,n.group.color+'b3',[2,3]);
    }
    for (const {a,b,reference} of graph.links) {
      const lit=focus && (a===focus || b===focus || a.group===focus || b.group===focus);
      c.globalAlpha = focus ? (lit ? 1 : .08) : reference ? .82 : .42;
      segment(c,a,b,reference ? '#faf7ff' : lit ? '#d4dfff' : '#aabade',reference ? [] : [7,5]);
    }
    for (const p of points) {
      c.globalAlpha = p.dim ? .42 : 1;
      const color = p.color ?? p.group.color, r=p.r;
      if (p.record) {
        glow(c,p.px,p.py,r*3.7,color+'a5');
        dot(c,p.px,p.py,r,color);
        dot(c,p.px,p.py,r*.57,'#ffffffcf');
      } else {
        const s=r*1.72;
        c.drawImage(tiles.get(color).orb,p.px-s,p.py-s,s*2,s*2);
      }
      if (p===focus || p===active) {
        c.beginPath();
        c.arc(p.px,p.py,r+7,0,tau);
        c.strokeStyle = '#fff';
        c.lineWidth=1.5;
        c.stroke();
      }
    }
    c.globalAlpha=1;
    // Labels occupy screen space, so zooming in reveals more of them.
    const boxes=points.map(p => [p.px-p.r-4,p.py-p.r-4,p.px+p.r+4,p.py+p.r+4]);
    boxes.push([0,0,w>550 ? 315 : 175,top+6],[w-150,0,w,top],[w-182,h-56,w,h],[0,h-45,250,h]);
    const ordered = drag?.point ? [drag.point,...points.filter(p=>p!==drag.point)] : points;
    const showLabels=labels.getAttribute('aria-pressed')==='true';
    for (const p of ordered) {
      const label=p.el.firstChild;
      if (p.record && !showLabels && p!==focus && p!==active) { label.hidden=true; continue; }
      const len = Math.min(p.record ? (w<560 ? 96 : w<990 ? 150 : 198) : 164, w*.36);
      const size = p.record ? (w<700 ? 12 : 13) : (w<700 ? 14 : 16);
      label.style.fontSize = size+'px';
      c.font=(p.record ? '400 ' : '600 ')+size+'px "Segoe UI",sans-serif';
      const textWidth=c.measureText(name(p)).width+12;
      const width=Math.min(len,textWidth);
      const height=p.record ? (w>=750 && textWidth>len ? 36 : 18) : 22;
      label.style.maxHeight=height+'px';
      const below=p.r+height/2+6;
      const offsets=[[0,below],[0,-below],[p.r+width/2+5,0],[-p.r-width/2-5,0]];
      if (!p.record) offsets.push([0,0]);
      let placed=false;
      for (const [x,y] of offsets) {
        const left=p.px+x-width/2, top=p.py+y-height/2;
        if (x===0 && y===0) label.classList.add('centered');
        else label.classList.remove('centered');
        if ((x || y) && (left<3 || top<2 || left+width>w-3 || top+height>h-3 ||
          boxes.some(([l,t,r,b])=>left<r+3 && top<b+2 && left+width>l-3 && top+height>t-2))) continue;
        boxes.push([left,top,left+width,top+height]);
        label.style.width=width+'px';
        label.style.left='calc(50% + '+x+'px)';
        label.style.top='calc(50% + '+y+'px)';
        placed=true;
        break;
      }
      label.hidden=!placed;
    }
  }
  function reset() {
    dx=dy=0;
    scale(1);
  }
  function scale(value,x=0,y=0) {
    const next=Math.max(.6,Math.min(3.5,value));
    dx=x+(dx-x)*next/zoom;
    dy=y+(dy-y)*next/zoom;
    zoom=next;
    fit.textContent=Math.round(zoom*100)+'%';
    $('#map-less').disabled=zoom<=.6;
    $('#map-plus').disabled=zoom>=3.5;
    schedule();
  }
  function expand(value) {
    root.toggleAttribute('data-wide',value);
    wide.setAttribute('aria-pressed',String(value));
    wide.title=value ? 'Show search' : 'Expand map';
    wide.setAttribute('aria-label',wide.title);
    reset();
  }
  function choose(p) {
    active=p;
    hover=null;
    if (p && root.hasAttribute('data-wide')) expand(false);
    select(p,graph);
    schedule();
  }
  function show(records,empty='No memories to map') {
    endDrag(true);
    layout.reset();
    graph=constellation(records);
    active=hover=null;
    layer.replaceChildren();
    select(null,graph);
    for (const p of items()) {
      const b=p.el=document.createElement('button');
      b.className=p.record ? 'satellite' : 'topic';
      const label=document.createElement('span');
      label.textContent=name(p);
      b.title=p.record ? name(p) : name(p)+' · '+p.members.length;
      b.setAttribute('aria-label',b.title);
      b.style.setProperty('--color',p.color ?? p.group.color);
      b.append(label);
      b.onpointerenter=()=>{hover=p; schedule();};
      b.onfocus=()=>{
        if (b.matches(':focus-visible') && (p.px<0 || p.py<0 || p.px>field.clientWidth || p.py>field.clientHeight)) reset();
        hover=p;
        schedule();
      };
      b.onblur=b.onpointerleave=()=>{hover=null; schedule();};
      b.setAttribute('aria-description','Drag or use the arrow keys to move. Press Enter to open.');
      b.onclick=e=>{
        if (ignoreClick===b && e.detail!==0) { ignoreClick=null; return; }
        choose(p);
      };
      layer.append(b);
    }
    const count=graph.nodes.length;
    $('#map-count').textContent=count ? (records.length>count ? 'Last '+count+' of '+records.length : count)+
      (count===1 ? ' record' : ' records')+'  /  '+graph.groups.length+(graph.groups.length===1?' group':' groups') : '';
    $('#map-empty').hidden=!!count;
    $('#map-empty').textContent=empty;
    key[0].hidden=!count;
    key[1].hidden=!graph.links.some(l=>!l.reference);
    key[2].hidden=!graph.links.some(l=>l.reference);
    reset();
    return graph;
  }
  fit.onclick=reset;
  wide.onclick=()=>expand(!root.hasAttribute('data-wide'));
  $('#map-plus').onclick=()=>scale(zoom*1.25);
  $('#map-less').onclick=()=>scale(zoom/1.25);
  field.onwheel=e=>{
    if(e.ctrlKey || !graph.nodes.length) return;
    e.preventDefault();
    if (drag) return;
    const box=field.getBoundingClientRect();
    const {top,height}=viewport();
    scale(zoom*Math.exp(-e.deltaY*.0014),e.clientX-box.left-box.width/2,e.clientY-box.top-top-height/2);
  };
  function endDrag(cancelled) {
    if (!drag) return;
    const {point,action,target}=drag;
    drag=null;
    action.finish(cancelled);
    // Pointer capture generates a click on the pressed button even after a
    // long drag. Suppress that click only. Keyboard activation has detail 0.
    ignoreClick=point && (action.moved || cancelled) ? target : null;
    field.removeAttribute('data-dragging');
    target.classList.remove('held');
    if (target.hasPointerCapture(action.pointerId)) target.releasePointerCapture(action.pointerId);
    if (!point && !action.moved && !cancelled) choose(null);
    if (action.moved || cancelled) hover=null;
    schedule();
  }
  field.onpointerdown=e=>{
    if (drag || e.button!==0 || !e.isPrimary || !graph.nodes.length) return;
    ignoreClick=null;
    const target=e.target.closest('button') ?? field;
    const point=items().find(p=>p.el===target);
    const startX=dx,startY=dy;
    const action=point ? layout.begin(point,zoom) : {
      move(x,y) { dx=startX+x; dy=startY+y; },
      cancel() { dx=startX; dy=startY; },
      commit() {},
    };
    target.setPointerCapture(e.pointerId);
    drag={point,target,action:gesture(e,action)};
  };
  function movePointer(e) {
    if (!drag || drag.action.pointerId!==e.pointerId) return;
    const {action,target}=drag;
    action.move(e);
    if (!action.moved) return;
    field.toggleAttribute('data-dragging',true);
    if (drag.point) target.classList.add('held');
    schedule();
  }
  field.onpointermove=movePointer;
  field.onpointerup=e=>{
    if (drag?.action.pointerId!==e.pointerId) return;
    movePointer(e);
    endDrag(false);
  };
  field.onpointercancel=field.onlostpointercapture=e=>{
    if (drag?.action.pointerId===e.pointerId && (e.type==='pointercancel' || drag.target===e.target)) endDrag(true);
  };
  window.addEventListener('blur',()=>endDrag(true));
  window.addEventListener('keydown',e=>{
    if (e.key==='Escape' && drag) {
      e.preventDefault();
      e.stopPropagation();
      endDrag(true);
    }
  },true);
  root.addEventListener('keydown',e=>{
    if (drag || e.altKey) return;
    if (e.ctrlKey || e.metaKey) {
      if (e.key.toLowerCase()==='z' && !e.shiftKey && layout.canUndo) {
        e.preventDefault();
        undo.click();
      }
      return;
    }
    const point=items().find(p=>p.el===e.target);
    if (!point) return;
    const vector={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
    if (!vector) return;
    e.preventDefault();
    const step=e.shiftKey ? 36 : 10, action=layout.begin(point,zoom);
    action.move(vector[0]*step,vector[1]*step);
    action.commit();
    schedule();
  });
  undo.onclick=()=>{ endDrag(true); layout.undo(); schedule(); };
  restore.onclick=()=>{ endDrag(true); layout.reset(); reset(); };
  labels.onclick=()=>{
    const visible=labels.getAttribute('aria-pressed')!=='true';
    labels.setAttribute('aria-pressed',String(visible));
    labels.title=visible ? 'Hide memory labels' : 'Show memory labels';
    schedule();
  };
  function frame(group) {
    const {width,height}=viewport();
    const radius=Math.max(45,...group.members.map(n=>Math.hypot(n.left-group.left,n.top-group.top)+n.size));
    scale(Math.min(width,height)*.4/radius);
    dx=(width/2-group.left)*zoom;
    dy=(height/2-group.top)*zoom;
    if (matchMedia('(max-width:890px)').matches) field.scrollIntoView({block:'nearest'});
  }
  new ResizeObserver(()=>{ endDrag(true); schedule(); }).observe(field);
  return {show,choose,expand,frame,highlight(id) {
    hover=graph.nodes.find(n=>n.record.id===id);
    schedule();
  }};
}
