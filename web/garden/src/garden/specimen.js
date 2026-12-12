// A single botanical study for each record in the walk, reading room and reader.
// Markup depends only on the generated plant, never on stored text or identifiers.
const turn = (n,draw) => Array.from({length:n},(_,i)=>
  '<g transform="rotate('+ (360*i/n) +')">'+draw(i)+'</g>').join('');
const paint = (a,t) => '#' + a.pigment.map(channel=>{
  const value=t<0 ? channel*(1+t) : channel*(1-t)+t;
  return Math.round(value*255).toString(16).padStart(2,'0');
}).join('');
const ring = (count,length,width,tint) => turn(count, i =>
  `<ellipse cy="-${length*.5}" rx="${width}" ry="${length*.51}" fill="${tint[i%2]}"/>
   <path d="M0 -2 Q-1 -5 0 -${length*.81}" stroke="#fff" opacity=".55"/>`);

export function illustration(a) {
  const petal=paint(a,0), shade=paint(a,-.28), blush=paint(a,.46), snow=paint(a,.73);
  let head;
  if(a.stone){
    const slab=(y,x,r,tint)=>`<ellipse cx="${x}" cy="${y}" rx="${r}" ry="${r*.41}" fill="${tint}"/>
      <path d="M${x-r*.8} ${y}q${r*.5} ${-r*.47} ${r*1.2} ${-r*.23}" fill="none" stroke="${snow}"/>`;
    head=slab(33,21,14,shade)+(a.form==='river stone'?'':slab(25,23,10,petal)+slab(19,20,7,blush))+
      `<path d="M29 28Q37 19 33 10M34 19Q42 16 42 10Q36 12 34 19" fill="#84a577" stroke="#5c8558"/>
      <circle cx="32" cy="10" r="3.5" fill="#f5bf6d"/>`;
  } else if(a.form==='bearded iris'){
    head=`<path d="M22 20C6 0 18 2 22 6C30 -2 38 6 22 20" fill="${petal}"/>
      <path d="M22 19Q7 9 4 26Q15 17 22 21Q31 18 40 25Q35 9 22 19" fill="${blush}"/>
      <path d="M22 19Q9 28 22 32Q35 28 22 19" fill="${shade}"/>
      <path d="M14 19L22 20L32 18M22 20V26" stroke="#f7cc58" fill="none" stroke-width="2"/>`;
  } else if(['foxglove','winterberry','lavender'].includes(a.form)){
    head='<path d="M22 4V27" stroke="#567c4f" stroke-width="2"/>'+
      Array.from({length:9},(_,i)=>{
        const side=i%2===0?1:-1;
        const x=i ? 22+side*(2+i*.55) : 22;
        const y=5+i*2.6;
        return `<g transform="translate(${x} ${y}) rotate(${side*29})">
          <ellipse rx="3" ry="${a.form==='winterberry'?3:4.4}" fill="${i%2?petal:shade}"/>
          <circle cy="-1" r="1.5" fill="${blush}" stroke="none"/></g>`;
      }).join('');
  } else if(a.form==='rose' || a.form==='camellia'){
    head=`<g transform="translate(22 17)"><circle r="14" fill="${shade}"/>
      ${turn(5,i=>`<path d="M-10 -3Q-14 -14 -3 -14Q6 -15 10 -5Q-2 -8 -10 -3" fill="${i%2?blush:petal}"/>`)}
      <g transform="rotate(33) scale(.7)">${turn(5,i=>`<path d="M-10 -2Q-13 -16 1 -13Q8 -11 10 0Q-3 -8 -10 -2" fill="${i%2?snow:petal}"/>`)}</g>
      <path d="M-5 2 Q-4 -7 4 -4 Q9 3 -1 4 Q-4 -2 2 -1" stroke="${snow}" stroke-width="1.45" fill="${shade}"/></g>`;
  } else if(a.form==='tulip' || a.form==='poppy'){
    head=`<g transform="rotate(-9 22 20)">
      <path d="M15 23Q11 13 21 3Q33 11 28 23" fill="${blush}"/>
      <path d="M22 28C10 28 9 17 10 6C20 8 25 17 25 23" fill="${petal}"/>
      <path d="M20 28Q16 16 34 6Q36 26 20 28" fill="${shade}"/>
      <path d="M20 26Q23 14 32 10" fill="none" stroke="${snow}"/>
      ${a.form==='poppy'?'<ellipse cx="22" cy="13" rx="8" ry="4" fill="#654037"/><ellipse cx="22" cy="13" rx="5" ry="2" fill="#eeb956"/>':''}</g>`;
  } else if(a.form==='bellflower'){
    head=`<path d="M19 31Q9 -1 27 8" stroke="#5a804e" stroke-width="2" fill="none"/>
      <g transform="rotate(-23 28 13)"><path d="M17 24C24 18 15 6 27 6C38 7 31 18 39 24Q33 21 28 27Q22 21 17 24" fill="${petal}"/>
      <path d="M25 8Q27 18 22 21M28 9Q28 22 33 22" fill="none" stroke="${blush}"/>
      <path d="M26 25L26 29M30 25L31 28" stroke="#f0b554" stroke-width="2"/></g>`;
  } else if(a.form==='hydrangea'){
    head=`<g transform="translate(22 17)">${turn(7,i=>`<circle cy="9" r="6" fill="${i%2?petal:blush}"/>
      <circle cy="10" r="1.5" fill="${snow}"/>`)}<circle r="6" fill="${petal}"/></g>`;
  } else {
    const sun=a.form==='sunflower', count=sun?15:10;
    head=`<g transform="translate(22 17) rotate(${a.structure*17})">
      ${ring(count,15,sun?3.1:4,[petal,blush])}
      <g transform="rotate(14)">${ring(count,11,2.6,[shade,petal])}</g>
      <circle r="${sun?6.6:4.6}" fill="${sun?'#8c5129':'#f1b04e'}"/>
      ${turn(8,()=>`<circle cy="-${sun?4:2.7}" r=".7" fill="#ffe195" stroke="none"/>`)}</g>`;
  }
  const leaves=a.stone?'':`<g fill="#75a16d" stroke="#51734f" stroke-width=".9">
    <path d="M22 42Q19 32 ${a.form==='bellflower'?'19 28':'22 16'}" fill="none" stroke-width="1.9"/>
    <path d="M22 39Q12 40 7 29Q18 29 22 39"/>
    <path d="M21 37Q24 27 37 28Q30 38 21 37" fill="#568663"/>
    <path d="M12 33L21 39M22 36L32 31" stroke="#c6dba2" fill="none"/></g>`;
  return `<svg class="sg-study" viewBox="0 0 44 44" width="40" height="40" aria-hidden="true">
    ${leaves}<g stroke="${shade}" stroke-width=".58" stroke-linejoin="round">${head}</g></svg>`;
}

// Keep a stable window at the ends so the first and last pages can be revisited.
export function pageWindow(length,at,count=5) {
  if(at<0 || at>=length)return [];
  const start=Math.max(0,Math.min(length-count,at-Math.floor(count/2)));
  return Array.from({length:Math.min(count,length)},(_,n)=>start+n);
}
