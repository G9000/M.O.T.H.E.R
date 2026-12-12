// Screen coordinates use CSS pixels, independent of the internal render scale.
export function visiblePlants(stops,eye,project,width,height) {
  const candidates=[];
  for(const stop of stops) {
    const dx=stop.x-eye.x,dz=stop.z-eye.z;
    const distance=Math.hypot(dx,dz);
    if(distance>9 || distance<.14)continue;
    // Keep badges off the near cherry trunks when a flower is behind one.
    if([-5.6,5.6].some(x=>{
      const t=((x-eye.x)*dx+(7.6-eye.z)*dz)/(distance*distance);
      return t>0 && t<1 && Math.hypot(eye.x+t*dx-x,eye.z+t*dz-7.6)<.49;
    }))continue;
    const tips=[project(stop.center),project(stop.partner)].filter(p=>p.z>0 && p.z<1);
    if(!tips.length)continue;
    const base=project([stop.x,stop.y,stop.z]);
    const top=tips.reduce((a,b)=>a.y<b.y?a:b);
    const x=top.x,y=top.y;
    if(x < -50 || x>width+50 || y < -80 || y>height+50)continue;
    const radius=Math.max(18,Math.min(62,height*.185/Math.max(1,distance)));
    candidates.push({stop,x,y,tips,base,distance,radius});
  }
  return candidates.sort((a,b)=>a.distance-b.distance);
}

// Give nearby plants widely spaced, easy-to-tap markers. The unmarked
// plants remain selectable by touching a petal or through the book.
export function markers(plants,width,height,titles=false) {
  const picked=[];
  const gap=titles?Math.min(198,width*.46):68;
  const top=titles?112:78;
  for(const p of plants){
    if(p.y<top || p.y>height-15 || p.x<23 || p.x>width-23)continue;
    if(p.x>width-196 && p.y<144)continue;
    if(p.x<184 && p.y>height-60)continue;
    const left=Math.max(gap/2,Math.min(p.x,width-gap/2));
    if(picked.some(q=>Math.abs(left-q.left)<gap && Math.abs(p.y-q.y)<(titles?92:70)))continue;
    picked.push({...p,left});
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
      if(delta<p.radius && score<closest){closest=score;hit=p.stop;}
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
