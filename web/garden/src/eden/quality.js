const desktop = [1, .82, .60];
const touch = [.65, .54, .44];

export function renderSize(w,h,dpr,compact,quality) {
  const budget = compact ? 1_000_000 : 3_000_000;
  const scale = quality / (compact ? touch[0] : desktop[0]);
  const density = compact ? Math.min(1.5,dpr) : Math.min(1.7,Math.max(1.28,dpr));
  const ratio = Math.min(density,Math.sqrt(budget/(w*h)))*scale;
  return {width:Math.max(1,Math.floor(w*ratio)),height:Math.max(1,Math.floor(h*ratio))};
}

// Seconds of sustained pressure, not a count of unrelated long frames.
export function frameBudget(compact) {
  const levels = compact ? touch : desktop;
  let tier=0, slow=0, fast=0, idle=0, cooldown=0;
  function change(next) {
    tier=next;
    slow=fast=0;
    cooldown=.35;
  }
  return {
    get quality() { return levels[tier]; },
    update(dt,moving) {
      cooldown=Math.max(0,cooldown-dt);
      if(!moving) {
        slow=fast=0;
        idle+=dt;
        if(tier && idle>=.32) change(0);
        return;
      }
      idle=0;
      if(cooldown>0)return;
      slow=dt>.026 ? slow+Math.min(.07,dt) : Math.max(0,slow-2*dt);
      fast=dt<.019 ? fast+dt : 0;
      if(tier<levels.length-1 && slow>=.20) change(tier+1);
      else if(tier && fast>=1.8) change(tier-1);
    },
  };
}
