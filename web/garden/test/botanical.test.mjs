import test from 'node:test';
import assert from 'node:assert/strict';
import { illustration, pageWindow } from '../src/garden/specimen.js';
import { gardenAppearance, companionAppearance, FORMS, COMPANIONS } from '../src/garden/seed.js';
import { visiblePlants, gazePlant, hitPlant, markers } from '../src/eden/sight.js';

test('bookmarks reproduce every seed family without embedding record data or external assets',()=>{
  const unknown = new Set([...FORMS,...COMPANIONS]);
  for(let i=0;i<90;i++){
    const privateId='entry-<private>-'+i;
    const primary=gardenAppearance(privateId);
    for (const plant of [primary,companionAppearance(primary.seed)]) {
      unknown.delete(plant.form);
      const image=illustration(plant);
      assert.match(image,/^<svg /);
      assert.doesNotMatch(image,/private|script|href|url\(|NaN|undefined/);
      assert.equal(image,illustration({...plant}));
    }
  }
  assert.equal(unknown.size,0);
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
