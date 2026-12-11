import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createChartController,chartStatus,countdown} from '../../ui/chart-controller.mjs';
import {createSnapshotStore} from '../../ui/trend-controller.mjs';
const H=3_600_000, flush=()=>new Promise(r=>setImmediate(r));
function harness(){
  let time=11*H+37*60000, timer, active=true;
  const requests=[],computes=[],renders=[],subscriptions=[];
  const store=createSnapshotStore({now:()=>time,
    fetchHistory:(symbol,after)=>new Promise((resolve,reject)=>requests.push({symbol,after,resolve,reject})),
    calculate:(symbol,bars,end)=>{computes.push([symbol,end]);return {symbol,closedAtMs:end}}});
  const c=createChartController({store,visible:()=>active,windowVisible:async()=>active,
    subscribe:async args=>subscriptions.push(args),render:v=>renders.push(v),
    now:()=>time,schedule:f=>timer=f,cancel:()=>timer=null});
  return {c,requests,computes,subscriptions,renders,get view(){return renders.at(-1)},
    set(t){time=t;timer?.()},hide(){active=false;c.hide()},show(symbol='ETH'){active=true;c.show(symbol)},
    respond(end,count=1){const {symbol,resolve}=requests.at(-1);
      resolve({symbol,closedAtMs:end,serverTimeMs:end+1000,
        candles:Array.from({length:count},(_,i)=>({time:(end-(count-i)*H)/1000}))})},
    stream(time,volume,closed=false,session=1){
      c.receive({session,bar:{time:time/1000,volume,closed,eventMs:time+volume*1000}});
    }};
}
test('cumulative volume, clock, final message and next bar share one close retry',async()=>{
  assert.equal(countdown(11*H+37*60000),'00:23:00');
  const h=harness();h.show();await flush();h.respond(11*H);await flush();
  h.stream(11*H,20);h.stream(11*H,25);h.stream(11*H,18);
  assert.equal(h.view.bar.volume,25);
  h.set(12*H+37*60000);
  h.stream(11*H,26,true);h.stream(12*H,1);
  await flush();assert.equal(h.requests.length,2);
  h.respond(11*H,0);await flush();
  assert.equal(h.view.state,'stale');assert.equal(h.view.entry.closedAtMs,11*H);
  h.stream(12*H,2);await flush();assert.equal(h.requests.length,2);
  h.set(12*H+37*60000+1001);await flush();assert.equal(h.requests.length,3);
  h.respond(12*H);await flush();
  assert.equal(h.view.state,'ready');assert.equal(h.view.bar.volume,2);
  assert.equal(h.view.entry.candles.length,2);assert.equal(h.computes.length,2);
  h.stream(11*H,27,true);assert.equal(h.view.bar.volume,2);
});
test('initial failure, short history, quote and stream outages recover independently',async()=>{
  const h=harness();h.show();await flush();h.requests[0].reject(Error('断网'));await flush();
  assert.match(chartStatus(h.view),/读取失败/);h.c.retry();await flush();h.respond(11*H);await flush();
  h.c.quote([{symbol:'ETH',stale:true}]);h.c.receive({session:1,bar:null});
  assert.match(chartStatus(h.view),/样本不足.*盘中数据延迟.*报价已过期/);
  h.stream(11*H,15);assert.equal(h.view.delayed,false);assert.equal(h.view.quote.stale,true);
  h.c.quote([{symbol:'ETH',stale:false}]);assert.equal(chartStatus(h.view),'样本不足');
  h.show('BTC');await flush();h.stream(11*H,22,false,1);
  assert.equal(h.view.bar,undefined);assert.equal(h.view.symbol,'BTC');
});
test('two hidden closes produce no work and restore only the latest missing tail',async()=>{
  const h=harness(); h.show();await flush();h.respond(11*H);await flush();
  h.hide();const n=h.renders.length;
  h.set(12*H+37*60000);h.stream(12*H,25);h.set(13*H+37*60000);await flush();
  assert.deepEqual(h.subscriptions.map(s=>s.symbol),['ETH',null]);
  assert.equal(h.renders.length,n);
  assert.equal(h.requests.length,1);assert.equal(h.computes.length,1);
  h.show();await flush();
  assert.equal(h.requests[1].after,11*H);
  h.respond(13*H,2);await flush();
  assert.deepEqual(h.computes,[['ETH',11*H],['ETH',13*H]]);
  assert.deepEqual(h.subscriptions.map(s=>s.symbol),['ETH',null,'ETH']);
});
