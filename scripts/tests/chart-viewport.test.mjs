import test from 'node:test';
import assert from 'node:assert/strict';
import {chartWindow,zoomAt} from '../../ui/chart-viewport.mjs';

test('anchored candle survives new closes, prepends and eviction',()=>{
  const series=Array.from({length:800},(_,time)=>({time}));
  for(const list of [series,series.slice(10),[{time:-1},...series,{time:800}]]){
    const {start,end}=chartWindow(list,44,722);
    assert.equal(list[end-1].time,722);
    assert.equal(end-start,44);
    assert.equal(chartWindow(list,44,null).end,list.length);
  }
});
test('zoom retains the time under pointer to within half a bar',()=>{
  for(const fraction of [0,.14,.5,.75,1]){
    const {count,end}=zoomAt({start:210,end:253},.8,fraction,800);
    assert.ok(Math.abs(end-count+fraction*count-(210+fraction*43))<=.5);
  }
});
