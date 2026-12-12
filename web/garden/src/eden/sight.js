import { occluded } from './navigation.js';

// Screen coordinates use CSS pixels, independent of the internal render scale.
export function visiblePlants(stops,eye,project,width,height) {
  const candidates=[];
  for(const stop of stops) {
    const dx=stop.x-eye.x,dz=stop.z-eye.z;
    const distance=Math.hypot(dx,dz);
    if(distance>9 || distance<.14)continue;
    if(occluded(eye,stop))continue;
    // Drooping blooms and tall spikes can sit well away from the stem
    // endpoint. Use the actual illuminated crown for both gaze and touch.
    const tips=stop.crowns ? stop.crowns.map(crown=>{
      const [x,y,z]=crown.center;
      const point=project(crown.center);
      const edge=project([x,y+crown.radius,z]);
      const span=edge.z>0 && edge.z<1 ? Math.min(height*.22,Math.abs(edge.y-point.y)) : 0;
      return {x:point.x,y:point.y,z:point.z,span};
    }) : [project(stop.center),project(stop.partner)];
    const visible=tips.filter(p=>p.z>0 && p.z<1);
    if(!visible.length)continue;
    const base=project([stop.x,stop.y,stop.z]);
    const top=visible.reduce((a,b)=>a.y-(a.span||0)<b.y-(b.span||0)?a:b);
    const x=top.x,y=top.y;
    if(x < -50 || x>width+50 || y < -80 || y>height+50)continue;
    const radius=Math.max(18,Math.min(62,height*.185/Math.max(1,distance)));
    // Lift the thread above the petals, even on a large or zoomed display.
    const lift=Math.min(height*.22,Math.max(5,top.span || Math.abs(base.y-y)*.23));
    candidates.push({stop,x,y,tips:visible,base,distance,radius,lift});
  }
  return candidates.sort((a,b)=>a.distance-b.distance);
}

// Give nearby plants widely spaced, easy-to-tap markers. The unmarked
// plants remain selectable by touching a petal or through the book.
export function markerWidth(width, titles) {
  return titles ? Math.min(190, Math.max(118, Math.floor((width - 36) / 2))) : 42;
}

export function markers(plants,width,height,titles=false,priority=null) {
  const picked=[];
  const size=markerWidth(width,titles);
  const gap=titles?size+8:68;
  const thread=titles && width>650 && height>500 ? 42 : 23;
  const bar=Math.min(32,Math.max(12,Math.round(width*.023)))+44;
  const top=bar+thread+(titles ? (height<480?52:84) : 46);
  const first=priority && plants.find(p=>p.stop===priority);
  const ordered=first?[first,...plants.filter(p=>p!==first)]:plants;
  for(const plant of ordered){
    const p={...plant,y:plant.y-(plant.lift||0)};
    if(p.y<top || plant.y>height-15 || p.x<23 || p.x>width-23)continue;
    const pad=size/2+(width>650?28:10);
    // Across an open view, lead the eye outwards from the actual crown.
    // Leave edge and portrait labels directly above their stems.
    const side=p.x<width/2 ? -1 : 1;
    const reach=titles && width>840 && height>500 ? Math.min(width*.14,194) : 0;
    const left=Math.max(pad,Math.min(p.x+side*reach,width-pad));
    if(p.y>height-60 && (left-size/2<164 || (width<=620 && left+size/2>width-135)))continue;
    if(picked.some(q=>Math.abs(left-q.left)<gap && Math.abs(p.y-q.y)<(titles?102:70)))continue;
    picked.push({...p,left,thread});
    if(picked.length===(titles?4:6))break;
  }
  return picked;
}

export function hitPlant(plants,x,y) {
  let closest=Infinity,hit=null;
  for(const p of plants){
    for(const tip of p.tips){
      // Include the stem as well as the flower head, but never extend
      // the target below the ground or over to the neighbouring row.
      const end=p.base.z<1?Math.min(p.base.y,tip.y+p.radius*2.5):tip.y;
      const delta=Math.hypot(x-tip.x,Math.max(0,tip.y-y,y-end));
      const score=delta+.3*Math.abs(y-tip.y);
      if(delta<Math.max(p.radius,tip.span||0) && score<closest){closest=score;hit=p.stop;}
    }
  }
  return hit;
}

export function focusPlant(plants,width,height) {
  let nearest=Infinity,stop=null;
  for(const p of plants) {
    if(p.x<0 || p.x>width || p.y<0 || p.y>height)continue;
    const score=Math.hypot(p.x-width/2,p.y-height/2)+p.distance*14;
    if(score<nearest){nearest=score;stop=p.stop;}
  }
  return stop;
}

// Smaller than the "visit nearest" search. Empty views stay quiet, and
// a little hysteresis keeps adjacent pairs from flickering as you turn.
export function gazePlant(plants,width,height,previous=null) {
  const reach=Math.min(width,height)*.102;
  let best=Infinity,stop=null;
  for(const plant of plants){
    const held=previous===plant.stop;
    const radius=Math.max(plant.radius,reach);
    for(const tip of plant.tips){
      if(tip.x<0 || tip.x>width || tip.y<0 || tip.y>height)continue;
      const distance=Math.hypot(tip.x-width/2,tip.y-height/2);
      if(distance>radius*(held?1.26:1))continue;
      const score=distance/radius+.025*plant.distance-(held ? .16 : 0);
      if(score<best){best=score;stop=plant.stop;}
    }
  }
  return stop;
}
