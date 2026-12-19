import test from 'node:test';
import assert from 'node:assert/strict';
import { fitChoices, memoryLabel, navigation, pageWindow, revealCurrent } from '../src/garden/reading-nav.js';
import { visiblePlants, gazePlant, hitPlant, markers } from '../src/eden/sight.js';

test('bookmarks use readable text without decorative images, private IDs or external assets', () => {
  const ids = ['first-private-id', 'second-private-id'];
  const row = id => ({ id, title: id === ids[0] ? 'Ferry' : 'Snow & <rain>', kind: 'memory' });
  const { position, steps } = navigation(ids, 0, row, []);
  assert.match(position, /Ferry/);
  assert.equal(position.match(/aria-current="page"/g)?.length, 1);
  assert.ok(position.includes('aria-current="page" disabled>' + memoryLabel(row(ids[0]))));
  assert.ok(position.includes('data-jump="1">' + memoryLabel(row(ids[1]))));
  assert.match(position, /Snow &amp; &lt;rain&gt;/);
  assert.match(steps, /Snow &amp; &lt;rain&gt;/);
  assert.doesNotMatch(position + steps, /private-id|<rain>|<img|script|href|url\(|sg-study|rstudy/);
});

test('memory rows keep pinned and keepsake labels and escape record text', () => {
  const entry = { kind: 'memory', pinned: true, keepsake: true, title: 'A <ticket> & a map', area: 'personal' };
  const html = memoryLabel(entry);
  assert.match(html, /A &lt;ticket&gt; &amp; a map/);
  assert.match(html, /★ Keepsake · Personal/);
  assert.match(html, /<svg [^>]*aria-hidden="true"/);
});

test('showing the current memory scrolls only its list and leaves visible rows alone', () => {
  const list = {
    clientHeight: 200, scrollHeight: 500, scrollTop: 80,
    getBoundingClientRect: () => ({ top: 60, bottom: 260 }),
    querySelector: () => null,
  };
  const reveal = (top, height) => {
    list.querySelector = () => ({ getBoundingClientRect: () => ({ top, bottom: top + height, height }) });
    revealCurrent(list);
    return list.scrollTop;
  };
  revealCurrent(list);
  assert.equal(reveal(100, 74), 80);
  assert.equal(reveal(220, 74), 114);
  assert.equal(reveal(40, 74), 94);
  assert.equal(reveal(90, 240), 124);
  list.clientHeight = 0;
  assert.equal(reveal(10, 74), 124);
});

test('nearby memories fit the available side and reveal the selected row inside the menu', () => {
  const bounds = (top, bottom) => ({ getBoundingClientRect: () => ({ top, bottom }) });
  const selected = { offsetTop: 180, offsetHeight: 60 };
  const list = {
    clientHeight: 140, scrollTop: 0, querySelector: () => selected,
    style: { setProperty(key, value) { this[key] = value; } },
    toggleAttribute(key, value) { this[key] = value; },
  };
  const pane = bounds(60, 390);
  const place = top => fitChoices({ ...bounds(top, top + 40), querySelector: () => list }, pane);
  place(250);
  assert.equal(list['data-below'], false);
  assert.equal(list.style['--available'], '190px');
  assert.equal(list.scrollTop, 140);
  place(115);
  assert.equal(list['data-below'], true);
  assert.equal(list.style['--available'], '235px');
});

test('bookmark windows track the current page through ends and 96-record bed changes',()=>{
  for (const length of [1,2,5,6,96,97,420]) {
    for(let at=0;at<length;at++) {
      const pages=pageWindow(length,at);
      const phone=pageWindow(length,at,3);
      assert.equal(pages.length,Math.min(5,length));
      assert.equal(phone.length,Math.min(3,length));
      assert.ok(phone.includes(at));
      assert.ok(phone.every(p=>pages.includes(p)));
      assert.ok(pages[0]>=0 && pages.at(-1)<length);
    }
  }
  assert.deepEqual(pageWindow(4,-1),[]);
  assert.deepEqual(pageWindow(0,0),[]);
});

test('a drooping memory flower is selected by its lit petals rather than its stem tip',()=>{
  const stop={x:0,y:0,z:-3,center:[0,2,-3],partner:[1,.4,-3],crowns:[
    {center:[0,1,-3],radius:.37},{center:[1,.4,-3],radius:.12}]};
  const project=([x,y])=>({x:400+x*155,y:455-155*y,z:.8});
  const items=visiblePlants([stop],{x:0,z:0},project,800,600);
  assert.equal(gazePlant(items,800,600),stop);
  assert.equal(hitPlant(items,450,300),stop);
  assert.equal(hitPlant(items,400,145),null);
  const [marker]=markers(items,800,600);
  assert.ok(marker.y<245 && marker.y>235);
});
