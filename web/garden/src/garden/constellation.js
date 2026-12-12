// Derive the map only from records already visible in this view. A common
// title word is a navigation aid, never a new reference in the Garden.
const noise = new Set(('and the this that from into these for was with are about has have how will should ' +
  'his her its who what when why your our their you not new use more after before can one ' +
  'memory memories saved note notes synthetic update checkpoint decision').split(' '));
export const capacity = 24;
const palette = ['#aa93ff','#56dfca','#ffad6a','#69b6ff','#ff83ad','#d6e977'];
const categories = {owner_statement:'My accounts', model_inference:'Reflections', source:'Sources'};

function titleWords(title) {
  const words = new Map();
  for (const label of title.match(/[\p{L}\p{N}][\p{L}\p{M}\p{N}.-]*/gu) ?? []) {
    const key = label.replace(/[.-]+$/,'').toLowerCase();
    if (key.length >= 3 && key.length <= 32 && /\p{L}/u.test(key) && !noise.has(key)) words.set(key, label.replace(/[.-]+$/,''));
  }
  return words;
}

export function constellation(records) {
  const nodes = records.slice(-capacity).map(record => ({record, words:titleWords(record.title)}));
  const groups = [], links = [], words = new Map();
  for (const node of nodes) for (const [key,label] of node.words) {
    if (!words.has(key)) words.set(key, {key, label, members:[]});
    words.get(key).members.push(node);
  }
  function add(label, members, key) {
    const group = {label, members, key, color:palette[groups.length]};
    for (const member of members) member.group = group;
    groups.push(group);
  }
  // Greedy, disjoint groups. Ignore ubiquitous words and prefer specific names.
  const candidates = [...words.values()].filter(w => w.members.length > 1 && w.members.length <= nodes.length * .8);
  while (groups.length < 5) {
    const next = candidates.map(w => ({...w, members:w.members.filter(n => !n.group)}))
      .sort((a,b) => b.members.length - a.members.length || b.key.length - a.key.length)[0];
    if (!next || next.members.length < 2) break;
    add(next.label, next.members, next.key);
  }
  const remaining = nodes.filter(n => !n.group);
  const byType = new Map();
  for (const node of remaining) {
    const label = categories[node.record.basis] ?? node.record.kind;
    if (!byType.has(label)) byType.set(label, []);
    byType.get(label).push(node);
  }
  if (byType.size + groups.length > palette.length) add('Other titles',remaining);
  else for (const [label,members] of byType) add(label, members);
  for (const [i,a] of nodes.entries()) for (const b of nodes.slice(i+1)) {
    const reference = a.record.references?.includes(b.record.id) || b.record.references?.includes(a.record.id);
    const shared = a.group !== b.group && candidates.find(w => a.words.has(w.key) && b.words.has(w.key));
    if (reference || shared) links.push({a,b,reference:!!reference,word:reference ? undefined : shared.label});
  }
  return {groups,nodes,links};
}

// Co-ordinates are fractions of the usable field. Keep the largest topic
// central, leaving room for labels and the zoom toolbar at the edges.
const layouts = [
  [], [[.5,.5]], [[.31,.58],[.71,.38]],
  [[.34,.44],[.72,.29],[.64,.77]],
  [[.39,.45],[.77,.28],[.71,.76],[.22,.81]],
  [[.50,.48],[.22,.23],[.79,.23],[.76,.77],[.22,.78]],
  [[.44,.40],[.17,.21],[.75,.20],[.82,.62],[.52,.81],[.17,.71]],
];
export function positionGroups(groups, width, height) {
  const narrow = width < height;
  const scale = Math.min(width, height);
  const distance = (a,b) => Math.hypot(a.x-b.x,a.y-b.y);
  for (const [i,g] of groups.entries()) {
    const [u,v] = layouts[groups.length][i];
    g.x = width * (narrow ? v : u);
    g.y = height * (narrow ? u : v);
  }
  for (const [i,g] of groups.entries()) {
    const room = Math.min(...groups.filter(t => t !== g).map(t => distance(g,t)*.47),
      g.x-12,width-g.x-12,g.y-6,height-g.y-6,scale*.38);
    const n = g.members.length;
    const radius = Math.max(30, room);
    g.size = Math.min(radius*.35, 22 + Math.sqrt(n)*9);
    const inner = n > 10 ? Math.floor(n*.39) : 0;
    for (const [j,m] of g.members.entries()) {
      const ring = j < inner ? inner : n-inner;
      // Leave a gap directly below the globe for the group name.
      const angle = Math.PI/2 + ((j < inner ? j : j-inner)+.5)*Math.PI*2/ring +
        (j < inner ? .15 : .05) + (ring === 1 ? (i%2 ? -.85 : .85) : 0);
      const r = radius * (j < inner ? .61 : .91 + .09*Math.sin(j*4.5+i));
      m.x = g.x + Math.cos(angle)*r;
      m.y = g.y + Math.sin(angle)*r;
      m.size = Math.max(3,Math.min(8,radius*.065)) * (j%3 ? .83 : 1.16);
    }
  }
}
