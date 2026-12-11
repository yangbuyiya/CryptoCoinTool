import assert from 'node:assert/strict';
import test from 'node:test';
import {levelsFor,placePriceTags} from '../../ui/chart-levels.mjs';
import {sample} from '../fixtures/trend-samples.mjs';
import {analyzeHourly} from '../../ui/generated/trend-engine.mjs';
test('dense tags keep exact anchors, order and clearances',()=>{
  for(const y of [0,90,179]){
    const tags=[34,46,34,34].map((height,i)=>({height,anchorY:y+i/10}));
    const placed=placePriceTags(tags.reverse(),2,178);
    assert.ok(placed[0].boxY>=2);
    assert.ok(placed.at(-1).boxY+34<=178);
    placed.forEach((t,i)=>{
      assert.equal(t.anchorY,y+i/10);
      if(i)assert.ok(t.boxY>=placed[i-1].boxY+placed[i-1].height);
    });
  }
});
test('neutral, stale, insufficient and historical contexts cannot open new alerts',()=>{
  const {symbol,candles,closedAtMs}=sample(.06,800,10);
  const result=analyzeHourly(symbol,candles,closedAtMs);
  const view={entry:{result},state:'ready'};
  assert.equal(levelsFor(view).filter(t=>t.action).length,3);
  assert.deepEqual(levelsFor(view,null,true),[]);
  assert.ok(levelsFor({...view,state:'stale'}).every(t=>!t.action));
  result.forecast.direction='neutral';
  const refs=levelsFor(view,'short');
  assert.ok(refs.length && refs.every(t=>!t.action && ['support','resistance'].includes(t.id)));
  result.count=12;
  assert.deepEqual(levelsFor(view),[]);
});
