import test from 'node:test';
import assert from 'node:assert/strict';
import {analyzeHistory} from '../../ui/generated/trend-engine.mjs';
import {sample} from '../fixtures/trend-samples.mjs';

test('each prefix exposes turns only at confirmation and has causal MACD warmup',()=>{
  const bars=sample(.06,165,10).candles;
  const all=analyzeHistory(bars);
  assert.ok(all.turns.length>3);
  for(let n=1;n<=bars.length;n++){
    const prefix=analyzeHistory(bars.slice(0,n));
    assert.deepEqual(prefix.turns,all.turns.filter(t=>t.confirmedAt<n));
    assert.deepEqual(prefix.macd,all.macd.slice(0,n));
  }
  for(const t of all.turns)assert.ok(t.confirmedAt>t.index);
});
test('later inclusion does not rewrite the first confirmation time',()=>{
  const bars=[[4,2],[7,5],[5,3],[4.5,3.5]].map(([high,low],i)=>({
    high,low,open:low,close:high,time:1700000000+i*60,volume:3,closed:true}));
  assert.deepEqual(analyzeHistory(bars.slice(0,2)).turns,[]);
  assert.equal(analyzeHistory(bars).turns[0].confirmedAt,2);
});
