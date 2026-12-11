import test from 'node:test';
import assert from 'node:assert/strict';
import {prependHistory,createPager} from '../../ui/chart-history.mjs';
const bars=(n,count)=>Array.from({length:count},(_,i)=>({time:60*(n+i),close:1}));
test('overlaps are deduplicated, gaps and conflicts rejected, bounded page leaves latest intact',()=>{
  const latest=bars(9000,800),copy=structuredClone(latest);
  const merged=prependHistory(latest,bars(8200,801),'1m',1200);
  assert.equal(merged.added,800);assert.equal(merged.candles.length,1200);
  assert.deepEqual(latest,copy);
  assert.throws(()=>prependHistory(latest,bars(8199,800),'1m'),/连续/);
  assert.throws(()=>prependHistory(latest,[{time:540000,close:2}],'1m'),/冲突/);
});
test('empty page is terminal, superseded responses are discarded',async()=>{
  let finish;
  const pager=createPager({visible:()=>true,changed:()=>{},analyze:()=>assert.fail(),load:()=>new Promise(r=>finish=r)});
  const view={symbol:'T',interval:'1m',entry:{candles:bars(100,10)}};
  const load=pager.older(view);pager.reset();
  finish({symbol:'T',closedAtMs:6000000,candles:bars(80,20)});await load;
  assert.equal(pager.state,undefined);
  const end=pager.older(view);finish({symbol:'T',closedAtMs:6000000,candles:[]});await end;
  assert.equal(pager.state.end,true);
});
