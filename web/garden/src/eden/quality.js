// The first desktop level needs proof of spare GPU time. Everything else starts on the second.
const desktop = [1.4, 1, .82, .60];
const touch = [.65, .54, .44];
const ROOM = 3.5, HEAVY = 11, SAMPLES = 20;

export function renderSize(w,h,dpr,compact,quality) {
  const rich = quality>1;
  const budget = compact ? 1_000_000 : rich ? 8_300_000 : 3_000_000;
  const scale = compact ? quality/touch[0] : Math.min(1,quality);
  const density = compact ? Math.min(1.5,dpr) : rich ? Math.min(2,Math.max(1.4,dpr)) : Math.min(1.7,Math.max(1.28,dpr));
  const ratio = Math.min(density,Math.sqrt(budget/(w*h)))*scale;
  return {width:Math.max(1,Math.floor(w*ratio)),height:Math.max(1,Math.floor(h*ratio))};
}

// Seconds of sustained pressure, not a count of unrelated long frames.
export function frameBudget(compact) {
  const levels = compact ? touch : desktop;
  const base = compact ? 0 : 1;
  let top=base, tier=base, slow=0, fast=0, idle=0, cooldown=0;
  let roomy=0, heavy=0, strikes=0;
  function change(next) {
    // Losing the richest level means the GPU reading was too hopeful. Two chances per visit.
    if(top<base && next>top){top=base;strikes++;}
    tier=next;
    slow=fast=roomy=heavy=0;
    cooldown=.35;
  }
  return {
    get quality() { return levels[tier]; },
    get rich() { return tier<base; },
    /** @param {number} dt @param {unknown} moving @param {number} [cost] GPU milliseconds for one recent frame, when the browser reports them */
    update(dt,moving,cost) {
      cooldown=Math.max(0,cooldown-dt);
      if(cost!==undefined && cooldown===0) {
        if(tier<base) {
          heavy=cost>HEAVY ? heavy+1 : Math.max(0,heavy-1);
          if(heavy>=SAMPLES/2) change(base);
        } else if(tier===base && top===base && base && strikes<2) {
          roomy=cost<ROOM ? roomy+1 : 0;
          if(roomy>=SAMPLES) {top=0;change(0);}
        }
      }
      if(!moving) {
        slow=fast=0;
        idle+=dt;
        if(tier>top && idle>=.32) change(top);
        return;
      }
      idle=0;
      if(cooldown>0)return;
      slow=dt>.026 ? slow+Math.min(.07,dt) : Math.max(0,slow-2*dt);
      fast=dt<.019 ? fast+dt : 0;
      if(tier<levels.length-1 && slow>=.20) change(tier+1);
      else if(tier>top && fast>=1.8) change(tier-1);
    },
  };
}

// Frame intervals stop at the display's refresh rate. A timer query shows how much of one the GPU used.
export function gpuTimer(gl) {
  // Extensions belong to one context. Ask again after a reset.
  const find=()=>gl?.getExtension('EXT_disjoint_timer_query_webgl2') ?? null;
  let timer=find();
  let query=null, open=false, wait=0, lost=false;
  return {
    begin() {
      timer??=lost ? find() : null;
      if(timer)lost=false;
      if(!timer || query || wait-->0)return;
      query=gl.createQuery();
      open=!!query;
      if(open)gl.beginQuery(timer.TIME_ELAPSED_EXT,query);
    },
    end() {
      if(open)gl.endQuery(timer.TIME_ELAPSED_EXT);
      open=false;
    },
    /** @returns {number|undefined} */
    read() {
      if(!query || open || !gl.getQueryParameter(query,gl.QUERY_RESULT_AVAILABLE))return;
      const ms=gl.getQueryParameter(query,gl.QUERY_RESULT)/1e6;
      const valid=!gl.getParameter(timer.GPU_DISJOINT_EXT);
      gl.deleteQuery(query);
      query=null;
      wait=2;
      return valid && ms>0 ? ms : undefined;
    },
    reset() { timer=query=null; open=false; wait=0; lost=true; },
  };
}
