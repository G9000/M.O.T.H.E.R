function seeded(seed = 1) {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 4294967296;
  };
}

const WORDS = 'river lantern quiet harbor orchard letter morning thread compass meadow ember window garden bridge lark tide willow ladder cedar ribbon hearth kettle clover map'.split(' ');
const HARNESSES = ['claude-code', 'codex', 'chatgpt', 'owner', 'cursor'];

function sampleSize() {
  const requested = Number(new URLSearchParams(location.search).get('records'));
  return requested || (document.documentElement.dataset.start === 'walk' ? 14 : 420);
}

export function demoSnapshot(count = sampleSize()) {
  const rand = seeded(42);
  const pick = (a) => a[Math.floor(rand() * a.length)];
  const now = Date.UTC(2026, 10, 21);
  const day = 86400000;
  const records = [];
  for (let n = 0; n < count; n++) {
    const kind = pick(['memory', 'memory', 'memory', 'decision', 'task', 'task', 'checkpoint', 'artifact', 'action']);
    const status = {
      memory: n % 23 === 2 ? 'retracted' : 'active',
      decision: pick(['proposed', 'confirmed', 'confirmed', 'superseded']),
      task: pick(['todo', 'doing', 'blocked', 'done', 'done', 'cancelled']),
      checkpoint: 'active',
      artifact: 'active',
      action: pick(['pending', 'succeeded', 'succeeded', 'failed', 'unknown']),
    }[kind];
    const created = now - Math.pow(rand(), 1.4) * 300 * day;
    const revision = 1 + Math.floor(Math.pow(rand(), 3) * 9);
    const actor = pick(HARNESSES);
    const noun = pick(WORDS);
    const title = `${noun[0].toUpperCase()}${noun.slice(1)} ${pick(WORDS)} ${pick(['notes', 'plan', 'choice', 'idea', 'check', 'draft', 'promise', 'question'])}`;
    const history = [];
    for (let v = 1; v <= revision; v++) history.push({ revision: v, actor: v === 1 ? actor : pick(HARNESSES), at: new Date(created + (v - 1) * day * 2).toISOString(), changed: v === 1 ? null : ['content'], excerpt: `Invented example text, revision ${v}.` });
    records.push({
      id: `demo-${n.toString(16).padStart(6, '0')}-${Math.floor(rand() * 1e9).toString(16)}`,
      kind,
      status,
      title,
      content: `Invented example text number ${n}, written only to grow a demonstration garden. ${pick(WORDS)} and ${pick(WORDS)} by the ${pick(WORDS)}.`,
      truncated: false,
      revision,
      actor: history[history.length - 1].actor,
      createdAt: new Date(created).toISOString(),
      updatedAt: history[history.length - 1].at,
      references: [],
      history,
      historyOmitted: 0,
      ...(kind === 'checkpoint' ? { nextStep: 'Invented next step.' } : {}),
      ...(n % 41 === 0 ? { pinned: { actor: 'owner', pinnedAt: new Date(created).toISOString() } } : {}),
      ...(kind === 'task' && status === 'doing' && n % 3 === 0 ? { assignment: { assignee: 'codex', assignedBy: 'claude-code', assignedAt: new Date(created).toISOString() } } : {}),
    });
  }
  for (const r of records) if (rand() < 0.28) for (let i = 0; i < 1 + Math.floor(rand() * 3); i++) r.references.push(pick(records).id);
  for (const [i,r] of records.entries()) {
    r.area = ['personal','work','unclassified','mixed'][i%4];
    if (i%4) r.eventDate = {value:r.createdAt.slice(0,10)};
    if(r.kind==='memory')r.basis='source';
  }
  const examples=[
    ['The last ferry','We missed the last ferry by three minutes. We sat on the pier sharing oranges until the lights came on. I kept the blue ticket as a bookmark.','2021-03-14','2021-04-29'],
    ['Rain on the glass','The first six jasmine flowers opened together. We stood in the greenhouse listening to the rain on the roof.','2020-07-02','2020-07-03'],
    ['A letter in spring','A letter arrived with a sprig of pressed wisteria between its pages. There was no date on the envelope.',null,'2019-09-08'],
    ['A little longer on the pier','You kept the ticket even though you never boarded the boat. The unplanned hour together is the part of this story I keep coming back to.',null,'2021-04-30'],
    ['The red canoe','We drifted among the water lilies in a red canoe and watched the rain spread circles across the lake.','2017-06-23','2017-07-01'],
  ];
  examples.slice(0,count).forEach(([title,content,event,saved],i)=>{
    Object.assign(records[i],{title,content,area:'personal',actor:'demo',revision:1,history:[],status:'active',kind:'memory',
      basis:i===3?'model_inference':'owner_statement',references:i===3?[records[0].id]:[],createdAt:saved+'T12:00:00Z',
      updatedAt:saved+'T12:00:00Z',eventDate:event?{value:event}:null,keepsake:i===4,sources:[]});
  });
  const work=[
    ['The first field notebook','We chose paper that could take rain. Our field guide now opens with a blank page for a map.','work','2022-11-09'],
    ['The orchard survey','Place: North orchard\nTopic: Field guide\nA line of old plum trees marks the edge of the original garden. The team counted eleven.','work','2023-03-06'],
    ['A sketch for the greenhouse','Topic: Field guide\nWe kept a little of the pencil line in the final drawing of the old iron arch.','work','2023-05-24'],
    ['The day the proofs arrived','You left the first copy of the field guide by the kettle. Even after you got home, your hands still smelled of fresh ink.\n\n> Mira: You kept the pencil line.\n\n## The greenhouse page\n\nMira turned straight to the drawing of the iron arch. You had both spent an afternoon trying to get that curve right.\n\n## Details\n- When: 8 September 2023, 16:30\n- Time zone: Europe/London\n- Source: A conversation with Mira','mixed','2023-09-08'],
    ['February 27–28, 2024 | An unmarked envelope','Source: A conversation with Mira on Feb 27–28, 2024, Europe/London. Inside the envelope was a seed packet with one word written across the front in violet ink.','unclassified',null],
    ['Sundays at the piano','Person: Mira\nWe learned the same four bars every Sunday. By winter we could play them together without counting.','personal','2018-01-07'],
    ['The lemon tree','Person: Mira\nPlace: North orchard\nWe planted a lemon tree where the old shed used to stand.','personal','2018-03-26'],
  ];
  work.slice(0,Math.max(0,count-examples.length)).forEach(([title,content,area,event],index)=>{
    const row=records[index+examples.length];
    const date=(event||'2024-02-28')+'T12:00:00Z';
    Object.assign(row,{title,content,area,actor:'demo',revision:1,history:[],kind:'memory',status:'active',basis:'owner_statement',
      eventDate:event?{value:event}:null,createdAt:date,updatedAt:date,references:index===2?[records[6].id]:[],sources:[]});
    if (title === 'The day the proofs arrived') {
      row.sources = [{label:'Field guide proofs',uri:'https://example.test/field-guide/proofs'}];
      row.createdAt = row.updatedAt = '2023-09-09T10:15:00Z';
    }
  });
  const working = [
    {kind:'memory', title:'Oranges for the ferry', area:'personal', basis:'owner_statement',
      content:JSON.stringify({format:'mother.selected-conversation.v1', capturedAt:'2026-11-19T12:00:00Z',
        memorySpace:'working', originals:[{speaker:'user',text:'Remind me to pack two oranges for the ferry on Sunday.'}]})},
    {kind:'checkpoint', title:'The field guide proofs', area:'work',
      content:'We checked the orchard map against the drawings. The old plum trees are all there. I felt proud to see my grandfather’s orchard in print.',
      nextStep:'Ask the printer for a proof on the waterproof paper.'},
  ];
  const start = examples.length + work.length;
  records.slice(start, start + working.length).forEach((row, i) => {
    const date = '2026-11-19T12:00:00Z';
    records[start + i] = {id:row.id, ...working[i], memorySpace:'working', actor:'demo', status:'active',
      revision:1, createdAt:date, updatedAt:date, references:[], sources:[], history:[], historyOmitted:0, truncated:false};
  });
  const tags = [
    ['mementos'], ['greenhouse'], ['mementos', 'letters'], [], [],
    ['field-guide'], ['field-guide'], ['greenhouse', 'field-guide'], ['field-guide'], ['letters'],
  ];
  records.slice(0,tags.length).forEach((record,i) => { record.tags = tags[i]; });
  return { workspaceId: 'demo',generation:'demo-generation',generatedAt: new Date(now).toISOString(), total: count, shown: count, records };
}

/** Invented photos for the grove: little painted scenes, made here, with the fields the gallery listing carries. */
export async function demoMedia(count = 14) {
  const rand = seeded(7);
  const skies = [
    ['#7fb2e5', '#f8d9b0'],
    ['#f1a77f', '#ffe3b5'],
    ['#2f3d73', '#d17d8f'],
    ['#9ad0e8', '#e8f3ea'],
    ['#6f5aa8', '#f2b6c4'],
  ];
  const words = ['harbour at dusk', 'the old orchard', 'lanterns by the river', 'morning over the hill', 'a letter on the desk', 'snow on the ridge', 'the kitchen window'];
  const out = [];
  for (let i = 0; i < count; i++) {
    const wide = rand() < 0.6;
    const c = document.createElement('canvas');
    c.width = wide ? 960 : 640;
    c.height = wide ? 640 : 860;
    const g = c.getContext('2d');
    if (!g) continue;
    const [top, low] = skies[i % skies.length];
    const sky = g.createLinearGradient(0, 0, 0, c.height);
    sky.addColorStop(0, top);
    sky.addColorStop(0.7, low);
    g.fillStyle = sky;
    g.fillRect(0, 0, c.width, c.height);
    g.fillStyle = 'rgba(255, 245, 220, 0.9)';
    g.beginPath();
    g.arc(c.width * (0.2 + rand() * 0.6), c.height * (0.25 + rand() * 0.2), 30 + rand() * 40, 0, Math.PI * 2);
    g.fill();
    for (let h = 0; h < 3; h++) {
      g.fillStyle = `hsl(${100 + rand() * 60}, ${30 + h * 10}%, ${45 - h * 10}%)`;
      g.beginPath();
      g.moveTo(0, c.height);
      for (let x = 0; x <= c.width; x += 40) g.lineTo(x, c.height * (0.55 + h * 0.12) + Math.sin(x * 0.01 + h * 2 + i) * 30);
      g.lineTo(c.width, c.height);
      g.fill();
    }
    const blob = await new Promise((done) => c.toBlob(done, 'image/png'));
    const title = words[i % words.length];
    const at = new Date(Date.UTC(2026, 10, 20) - rand() * 300 * 86400000).toISOString();
    out.push({
      blob,
      item: {
        sha256: `de00${i.toString(16).padStart(60, '0')}`,
        variant: i % 3 ? 'derivative' : 'original',
        mediaType: 'image/png',
        width: c.width,
        height: c.height,
        uses: 1 + (i % 3),
        acquisitions: [{ originalFilename: `IMG_${2040 + i}.png`, acquiredAt: at, eventTime: { at, precision: 'day' }, origin: i % 4 ? 'captured' : 'screenshot' }],
        interpretations: i % 2 ? [{ predicate: 'mother.media:caption', text: `Invented caption: ${title}`, attribution: { producer: { name: 'demo-model' } } }] : [],
      },
    });
  }
  return out;
}
