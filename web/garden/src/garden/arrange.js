// Offsets belong only to the current map. Group offsets compose with each
// member's own offset, in fractions of the unzoomed map's usable area.
const clamp = (value,min,max) => Math.max(min,Math.min(value,max));
const origin = {x:0,y:0};
export function arrangement() {
  const shifts = new Map(), history = [];
  let width, height;

  function place(graph, w, h) {
    width=w;
    height=h;
    // A resize can switch the base layout between landscape and portrait.
    // Bound the display position without losing the original arrangement.
    const bound=(point,value,length)=>clamp(value,point.size+8,length-point.size-8);
    for (const group of graph.groups) {
      const parent=shifts.get(group) ?? origin;
      group.left=bound(group,group.x + parent.x*w,w);
      group.top=bound(group,group.y + parent.y*h,h);
      for (const node of group.members) {
        const offset=shifts.get(node) ?? origin;
        node.left=bound(node,node.x + (parent.x+offset.x)*w,w);
        node.top=bound(node,node.y + (parent.y+offset.y)*h,h);
      }
    }
  }

  function begin(point,zoom) {
    const previous=shifts.get(point);
    const parent=shifts.get(point.group) ?? origin;
    const start={
      x:(point.left-point.x)/width-parent.x,
      y:(point.top-point.y)/height-parent.y,
    };
    const moving=[point,...(point.members ?? [])];
    // Keep the whole group reachable at Fit, including individually moved dots.
    function bounds(dimension,axis) {
      const min=Math.min(...moving.map(p => p[axis]-p.size-8));
      const max=Math.max(...moving.map(p => p[axis]+p.size+8));
      return [Math.min(0,-min),Math.max(0,dimension-max)];
    }
    const horizontal=bounds(width,'left'), vertical=bounds(height,'top');
    const w=width,h=height;
    function cancel() {
      if (previous) shifts.set(point,previous);
      else shifts.delete(point);
    }
    function move(x,y) {
      shifts.set(point,{
        x:start.x + clamp(x/zoom,...horizontal)/w,
        y:start.y + clamp(y/zoom,...vertical)/h,
      });
    }
    function commit() {
      const current=shifts.get(point);
      if (!current || (current.x===start.x && current.y===start.y)) return cancel();
      history.push(cancel);
      if (history.length>40) history.shift();
    }
    return {move,commit,cancel};
  }

  return {
    place,begin,
    get changed() { return shifts.size>0; },
    get canUndo() { return history.length>0; },
    undo() { history.pop()?.(); },
    reset() { history.length=0; shifts.clear(); },
  };
}

// Small involuntary movements still count as a click. Crossing the threshold
// once makes this a drag, even if the pointer then returns to the start.
export function gesture(event,action) {
  const {clientX:x, clientY:y, pointerId, pointerType}=event;
  const threshold=pointerType==='touch' ? 8 : 4;
  let moved=false;
  return {
    pointerId,
    get moved() { return moved; },
    move(e) {
      if (e.pointerId!==pointerId) return;
      const dx=e.clientX-x, dy=e.clientY-y;
      if (!moved && Math.hypot(dx,dy)<threshold) return;
      moved=true;
      action.move(dx,dy);
    },
    finish(cancelled) {
      if (cancelled || !moved) action.cancel();
      else action.commit();
    },
  };
}
