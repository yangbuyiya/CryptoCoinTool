import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createSnapshotStore} from '../../ui/trend-controller.mjs';
import {analyzeHourly} from '../../ui/generated/trend-engine.mjs';
import {sample} from '../fixtures/trend-samples.mjs';

const {candles,closedAtMs} = sample(.02,801);
const H = 3600000;
const batch = symbol => ({symbol,closedAtMs,serverTimeMs:closedAtMs+1000,candles});
test('one confirmed snapshot shared between tabs, trimmed, time-aligned and LRU bounded',async()=>{
  let requests=0,calculations=0,active=true;
  const store=createSnapshotStore({now:()=>closedAtMs,fetchHistory:s=>{requests++; return batch(s)},
    calculate:(...args)=>{calculations++; return analyzeHourly(...args.slice(0,3))}});
  const a=store.read('ETH','1h',()=>active);
  const b=store.read('ETH','1h',()=>true);
  active=false;
  const entry=await b;
  assert.equal(await a,entry);
  assert.equal(await store.read('ETH','1h',()=>true),entry);
  assert.deepEqual([requests,calculations],[1,1]);
  assert.equal(entry.candles.length,800);
  assert.deepEqual(entry.result.macd.map(m=>m.time),entry.candles.map(c=>c.time));
  assert.equal(entry.result.higherCloseMs,closedAtMs-3*H);
  for(let i=0;i<7;i++) await store.read('COIN'+i,'1h',()=>true);
  assert.equal(store.peek('ETH'),entry);
  await store.read('BTC','1h',()=>true);
  assert.equal(store.peek('COIN0'),undefined);
  assert.equal(store.peek('ETH'),entry);
});
test('conflicting hourly history never overwrites a confirmed snapshot',async()=>{
  let now=closedAtMs;
  const store=createSnapshotStore({now:()=>now,fetchHistory:s=>now===closedAtMs?batch(s):
    {...batch(s),closedAtMs:now,serverTimeMs:now,candles:[{time:closedAtMs/1000},{time:closedAtMs/1000}]},
    calculate:()=>({})});
  const first=await store.read('ETH','1h',()=>true);
  now+=2*H;
  await assert.rejects(store.read('ETH','1h',()=>true),/不连续/);
  assert.equal(store.peek('ETH'),first);
});
