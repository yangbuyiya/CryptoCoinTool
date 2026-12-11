import test from 'node:test';
import assert from 'node:assert/strict';
import {analyzeHourly} from '../../ui/generated/trend-engine.mjs';
import {floorTime,shiftTime} from '../../ui/interval.mjs';
import {createChartController,countdown} from '../../ui/chart-controller.mjs';
import {createSnapshotStore} from '../../ui/trend-controller.mjs';
import {sample} from '../fixtures/trend-samples.mjs';

const now=Date.UTC(2026,11,11,11,37);
function batch(symbol,interval,count=800){
  const closedAtMs=floorTime(now,interval);
  const candles=sample(.06,count,10).candles.map((bar,i)=>({...bar,time:shiftTime(closedAtMs,interval,i-count)/1000}));
  return {symbol,serverTimeMs:now,closedAtMs,candles};
}
for(const [interval,parent] of [['1m','5m'],['5m','15m'],['15m','1h'],['30m','4h'],['1h','4h'],['4h','1d'],['1d','1w']]){
  test(interval+' excludes incomplete '+parent+' groups',()=>{
    const {symbol,candles,closedAtMs}=batch('ETHUSDT',interval);
    const result=analyzeHourly(symbol,candles,closedAtMs,interval);
    assert.equal(result.parent,parent);
    assert.equal(result.higherCloseMs,floorTime(closedAtMs,parent));
    assert.equal(analyzeHourly(symbol,candles.slice(-40),closedAtMs,interval).higherCloseMs,null);
  });
}
test('weekly background only uses independent natural months closed by the selected Monday',()=>{
  const weeks=batch('ETHUSDT','1w',400),months=batch('ETHUSDT','1M',110);
  for(const cutoff of [Date.UTC(2024,1,26),Date.UTC(2024,2,4),Date.UTC(2024,11,30),Date.UTC(2025,0,6)]){
    const bars=weeks.candles.filter(b=>shiftTime(b.time*1000,'1w')<=cutoff);
    const analyze=rows=>analyzeHourly(weeks.symbol,bars,cutoff,'1w',rows);
    assert.equal(analyze().higherCloseMs,null);
    const result=analyze(months.candles);
    assert.equal(result.higherCloseMs,floorTime(cutoff,'1M'));
    assert.deepEqual(result,analyze(months.candles.filter(b=>shiftTime(b.time*1000,'1M')<=cutoff)));
  }
  assert.equal(analyzeHourly(months.symbol,months.candles,months.closedAtMs,'1M').parent,null);
});
test('a late previous interval cannot publish, current interval uses exchange time',async()=>{
  const calls=[],frames=[];
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  const store=createSnapshotStore({now:()=>now,fetchHistory:(s,_,i)=>new Promise(done=>calls.push(()=>done(batch(s,i)))),
    calculate:(s,b,t,active,i)=>analyzeHourly(s,b,t,i)});
  const c=createChartController({store,visible:()=>true,windowVisible:async()=>true,subscribe:async()=>{},
    render:v=>frames.push(v),schedule:()=>0});
  c.show('ETHUSDT','1h');await tick();c.show('ETHUSDT','15m');await tick();
  calls[1]();await tick();calls[0]();await tick();
  assert.equal(frames.at(-1).entry.closedAtMs,Date.UTC(2026,11,11,11,30));
  assert.equal(countdown(now,'15m'),'00:08:00');
  assert.equal(store.peek('ETHUSDT','1h'),undefined);
  c.hide();
});
