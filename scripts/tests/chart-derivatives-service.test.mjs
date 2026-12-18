import test from 'node:test';
import assert from 'node:assert/strict';
import {setImmediate as flush} from 'node:timers/promises';
import {plan,dueAt,delay} from '../../ui/chart/derivatives/demand.mjs';
import {createFeed} from '../../ui/chart/derivatives/service.mjs';
import {defaults,toolIds} from '../../ui/chart/derivatives/settings.mjs';

const STEP=300_000,T=1_800_000_000_000;
function selected(...keys){
  return Object.fromEntries(toolIds.map(k=>[k,{on:keys.includes(k),params:defaults(k)}]));
}

// Run promise continuations between timer callbacks, even when simulating a
// minute in one tick. Deferred IPC replies can be delivered in arbitrary order.
function harness({request,calculate,subscribe,open}={}){
  let now=T;
  const scheduled=new Map(),calls=[],listeners=[],changes=[];
  function schedule(fn,delay,period){
    const id=Symbol();
    scheduled.set(id,{fn,at:now+delay,period});
    return id;
  }
  const timers={
    setTimeout:schedule,setInterval:(fn,ms)=>schedule(fn,ms,ms),
    clearTimeout:id=>scheduled.delete(id),clearInterval:id=>scheduled.delete(id)
  };
  async function tick(ms=0){
    const until=now+ms;
    await flush();
    while(scheduled.size){
      const [id,job]=[...scheduled].sort((a,b)=>a[1].at-b[1].at)[0];
      if(job.at>until)break;
      now=job.at;
      if(job.period)job.at+=job.period;
      else scheduled.delete(id);
      job.fn();await flush();
    }
    now=until;
  }
  async function invoke(name,args){
    calls.push({name,args,at:now});
    if(name==='derivatives_request')return request?.(args,now)??[{ts:args.beforeMs??now,oi:10}];
    if(name==='heatmap_calculate')return calculate?.(args)??{cutoff:args.cutoff,columns:[]};
    if(name==='derivatives_stream'&&args.active)return open?.(args);
  }
  async function listen(name,cb){
    const listener={name,emit:payload=>cb({payload}),off:false};
    listeners.push(listener);
    await subscribe?.();
    return ()=>{listener.off=true;};
  }
  const feed=createFeed({invoke,listen,changed:k=>changes.push(k),clock:()=>now,timers});
  const view={session:7,ownerSymbol:'BTCUSDT',symbol:'BTC-USDT-SWAP',
    source:'okxLast',interval:'15m',subscription:Promise.resolve(true)};
  function sync(items,cutoff=null,extra={}){
    feed.sync({...view,now,...extra},cutoff,items);
    return tick();
  }
  const sent=name=>calls.filter(c=>c.name===name).map(c=>c.args);
  const requests=kind=>sent('derivatives_request').filter(q=>!kind||kind===q.kind);
  return {feed,sync,tick,scheduled,calls,sent,requests,listeners,changes};
}

test('no demand, spot, unavailable subscription and late subscription create no work',async()=>{
  const h=harness(),all=selected(...toolIds),wait=Promise.withResolvers();
  await h.sync(selected());
  await h.sync(all,null,{source:'spot'});
  assert.deepEqual(h.calls,[]);
  await h.sync(all,null,{subscription:Promise.resolve(false)});
  assert.match(h.feed.error('events',{}),/会话/);
  await h.sync(all,null,{subscription:wait.promise});
  await h.sync(selected());
  wait.resolve(true);
  await h.tick(5000);
  assert.ok(h.calls.every(c=>c.name==='heatmap_clear'));
  assert.equal(h.listeners.length,0);
  assert.equal(h.scheduled.size,0);
});

test('OI requests merge only for equal periods and include the heatmap warm-up baseline',()=>{
  const items=selected('oi','heatmap','funding');
  items.heatmap.params.hours=48;
  const live=plan(items,false);
  assert.equal(live.jobs.get('oiHistory:5m').count,1153);
  assert.equal(live.jobs.get('marks:5m').count,1153);
  assert.equal(live.jobs.size,5);
  items.oi.params.period='1H';
  const history=plan(items,true);
  assert.equal(history.jobs.get('oiHistory:1H').count,100);
  assert.equal(history.jobs.get('oiHistory:5m').count,1153);
  assert.ok(!history.jobs.has('oi:')&&!history.jobs.has('funding:'));
  assert.equal(dueAt({kind:'ratio',period:'5m'},T+1234,false),T+STEP+1500);
  assert.equal(dueAt({kind:'ratio',period:'5m'},T+1234,true),Infinity);
});

test('heatmap works alone, survives disabling OI, and ignores rendering-only changes',async()=>{
  const h=harness(),items=selected('heatmap');
  await h.sync(items);
  await h.tick(100);
  assert.deepEqual(h.requests().map(q=>q.kind).sort(),['marks','oiHistory']);
  assert.ok(h.requests().every(q=>q.count===577&&q.beforeMs===T));
  assert.equal(h.listeners.length,0);
  assert.equal(h.feed.heat.cutoff,T);
  items.oi.on=true;
  await h.sync(items);
  assert.equal(h.requests('oi').length,1);
  items.oi.on=false;
  Object.assign(items.heatmap.params,{direction:'多仓',transparency:42,threshold:30});
  await h.sync(items);
  await h.tick(15100);
  const models=h.sent('heatmap_calculate');
  assert.equal(models.length,1);
  assert.deepEqual(models[0].params,{hours:24,leverage:[10,25,50],mmr:.5,halfLife:6,step:.25});
  assert.equal(h.requests('oi').length,1);
  await h.tick(STEP);
  assert.equal(h.requests('oiHistory').length,2);
  assert.equal(h.feed.heat.cutoff,T+STEP);
  await h.sync(selected());
  assert.equal(h.sent('heatmap_clear').length,1);
  assert.equal(h.feed.heat,undefined);
  assert.equal(h.scheduled.size,0);
});

test('coalesced model changes supersede late calculations without refetching candles',async()=>{
  const wait=Promise.withResolvers();
  const h=harness({calculate:({params})=>params.halfLife===6?wait.promise:{hours:params.halfLife}});
  const items=selected('heatmap');
  await h.sync(items);
  await h.tick(100);
  items.heatmap.params.halfLife=12;
  await h.sync(items);
  await h.tick(50);
  items.heatmap.params.halfLife=24;
  await h.sync(items);
  await h.tick(100);
  assert.deepEqual(h.feed.heat,{hours:24});
  wait.resolve({hours:6});
  await h.tick();
  assert.deepEqual(h.feed.heat,{hours:24});
  assert.equal(h.sent('heatmap_calculate').length,2);
  assert.equal(h.requests().length,2);
  assert.equal(h.changes.filter(k=>k==='heatmap').length,1);
  h.feed.stop();
});

test('two in flight at most, cancellation and exact chart scope reject previous responses',async()=>{
  const pending=[];
  const h=harness({request:()=>{
    const wait=Promise.withResolvers();pending.push(wait);return wait.promise;
  }});
  const items=selected('oi','funding','ratio','heatmap');
  await h.sync(items);
  assert.equal(pending.length,2);
  pending[0].resolve([{ts:T}]);
  await h.tick();
  assert.equal(pending.length,3);
  const changed={session:8,ownerSymbol:'ETHUSDT',symbol:'ETH-USDT-SWAP',source:'okxMark'};
  await h.sync(selected('ratio'),null,changed);
  assert.equal(h.sent('derivatives_cancel')[0].session,7);
  assert.equal(pending.length,4);
  pending[3].resolve([{ts:T,ratio:2}]);
  pending[1].resolve([{ts:T,oi:1000}]);
  pending[2].reject(new Error('旧合约超时'));
  await h.tick();
  assert.deepEqual(h.feed.read('ratio','5m'),[{ts:T,ratio:2}]);
  assert.deepEqual(h.feed.read('oiHistory','5m'),[]);
  assert.ok(!h.feed.error('ratio',{period:'5m'}));
  const q=h.requests().at(-1);
  assert.equal(q.session,8);
  assert.equal(q.symbol,changed.symbol);
  assert.equal(q.owner,changed.ownerSymbol);
  h.feed.stop();
  await h.tick(STEP);
  assert.equal(h.requests().length,4);
  assert.equal(h.scheduled.size,0);
});

test('changing a pending period cancels stale work and closing releases the last request',async()=>{
  const pending=[];
  const h=harness({request:()=>{
    const wait=Promise.withResolvers();pending.push(wait);return wait.promise;
  }});
  const items=selected('ratio');
  await h.sync(items);
  items.ratio.params.period='15m';
  await h.sync(items);
  assert.deepEqual(h.requests().map(q=>q.period),['5m','15m']);
  assert.notEqual(h.requests()[0].revision,h.requests()[1].revision);
  await h.sync(selected());
  assert.equal(h.sent('derivatives_cancel').length,2);
  for(const p of pending)p.resolve([{ts:T,ratio:3}]);
  await h.tick();
  assert.equal(h.scheduled.size,0);
  assert.deepEqual(h.changes,[]);
  assert.deepEqual(h.feed.read('ratio','15m'),[]);
});

test('live OI errors stay visible without blocking history, respect Retry-After and recover',async()=>{
  for(const [attempt,min] of [2000,4000,8000,16000,32000,60000].entries()){
    const pause=delay(attempt);
    assert.ok(pause>=min&&pause<=Math.min(60000,min+400));
  }
  let attempts=0;
  const h=harness({request:q=>{
    if(q.kind==='oi'&&++attempts===1)throw {message:'限流',retryAfterMs:7000};
  }});
  const items=selected('oi','ratio');
  await h.sync(items);
  assert.equal(h.feed.error('oi',items.oi.params),'限流');
  h.feed.retry();
  assert.equal(h.requests('oi').length,1,'手动重试也应遵守服务器的等待时间');
  assert.equal(h.feed.read('oiHistory','5m').length,1);
  assert.equal(h.feed.read('ratio','5m').length,1);
  await h.tick(6999);
  assert.equal(attempts,1);
  await h.tick(1);
  assert.equal(attempts,2);
  assert.ok(!h.feed.error('oi',items.oi.params));
  await h.tick(14999);
  assert.equal(attempts,2);
  await h.tick(1);
  assert.equal(attempts,3);
  h.feed.stop();
});

test('historical navigation debounces, retries only failed jobs and never polls live readings',async()=>{
  let ratio=0;
  const h=harness({request:q=>{
    if(q.kind==='ratio'&&++ratio===1)throw {message:'网络断开',retryAfterMs:5000};
  }});
  const items=selected(...toolIds),cutoff=T-2*STEP;
  await h.sync(items,T-STEP);
  await h.tick(100);
  await h.sync(items,cutoff);
  await h.sync(items,cutoff);
  await h.tick(179);
  assert.equal(h.requests().length,0);
  await h.tick(1);
  assert.equal(h.listeners.length,0);
  assert.deepEqual(h.requests().map(q=>q.kind).sort(),['fundingHistory','marks','oiHistory','ratio']);
  assert.ok(h.requests().every(q=>q.beforeMs===cutoff));
  assert.equal(h.feed.end(),cutoff);
  assert.equal(h.feed.error('ratio',items.ratio.params),'网络断开');
  await h.tick(4999);
  assert.equal(h.feed.heat.cutoff,cutoff);
  assert.equal(ratio,1);
  await h.tick(101);
  assert.equal(ratio,2);
  assert.ok(!h.feed.error('ratio',items.ratio.params));
  await h.tick(3*STEP);
  assert.equal(h.requests().length,5);
  h.feed.stop();
  assert.equal(h.scheduled.size,0);
});

test('a delayed realized rate is retried against its original settlement time only',async()=>{
  const settle=T+17000;
  const h=harness({request:(q,now)=>{
    if(q.kind==='funding')return [{ts:now,fundingTime:settle,nextFundingTime:T+4*STEP}];
    if(q.kind==='fundingHistory')return [{ts:now>=settle+30000?settle:T-STEP,realizedRate:.01}];
  }});
  await h.sync(selected('funding'));
  await h.tick(17000);
  assert.equal(h.requests('fundingHistory').length,2);
  await h.tick(60000);
  assert.equal(h.feed.read('fundingHistory')[0].ts,settle);
  await h.tick(120000);
  assert.equal(h.requests('fundingHistory').length,3);
});

test('funding history refreshes on reported settlement, not on every countdown tick',async()=>{
  const settle=T+17000;
  const h=harness({request:(q,now)=>{
    if(q.kind==='funding')return [{ts:now,fundingTime:settle,nextFundingTime:T+4*STEP}];
    if(q.kind==='fundingHistory')return [{ts:now>=settle?settle:T-STEP,realizedRate:.01}];
  }});
  await h.sync(selected('funding'));
  await h.tick(16999);
  assert.equal(h.requests('fundingHistory').length,1);
  await h.tick(1);
  assert.equal(h.requests('fundingHistory').length,2);
  await h.tick(42999);
  assert.equal(h.requests('funding').length,1);
  await h.tick(1);
  assert.equal(h.requests('funding').length,2);
  assert.equal(h.requests('fundingHistory').length,2);
  h.feed.stop();
});

test('standalone event list filters by side, threshold and limit without any history jobs',async()=>{
  const h=harness(),items=selected('events');
  Object.assign(items.events.params,{minimum:5,direction:'空仓',limit:20});
  await h.sync(items);
  const [id]=h.sent('derivatives_stream');
  const rows=Array.from({length:90},(_,i)=>({ts:T-i,price:100,size:i,side:i%2?'long':'short'}));
  h.listeners[0].emit({...id,state:'live',frameId:'batch',rows});
  const list=h.feed.stream.book.recent(h.feed.end(),items.events.params);
  assert.equal(list.length,20);
  assert.equal(list[0].size,6);
  assert.equal(list[19].size,44);
  assert.equal(h.requests().length,0);
  h.feed.stop();
  assert.equal(h.sent('derivatives_stream').at(-1).active,false);
});

test('events and distribution share one stream, filter foreign packets and record playback gaps',async()=>{
  const h=harness(),items=selected('events','distribution');
  await h.sync(items);
  items.events.on=false;
  await h.sync(items);
  assert.equal(h.requests().length,0);
  assert.equal(h.listeners.length,1);
  assert.equal(h.listeners[0].name,'derivatives-liquidations');
  assert.equal(h.sent('derivatives_stream').length,1);
  const id=h.sent('derivatives_stream')[0];
  const frame={...id,state:'live',frameId:'a',rows:[{ts:T,side:'long',size:5,price:100}]};
  for(const wrong of [{symbol:'ETH-USDT-SWAP'},{revision:-1},{session:6},{owner:'ETHUSDT'}]){
    h.listeners[0].emit({...frame,...wrong});
  }
  assert.deepEqual(h.feed.stream.book.sample(T,{}),[]);
  h.listeners[0].emit(frame);
  assert.equal(h.feed.stream.book.sample(T,{}).length,1);
  await h.tick(1000);
  await h.sync(items,T-STEP);
  assert.ok(h.listeners[0].off);
  assert.equal(h.sent('derivatives_stream')[1].active,false);
  h.listeners[0].emit({...frame,frameId:'late'});
  assert.deepEqual(h.feed.stream.book.sample(h.feed.end(),{}),[]);
  await h.tick(5000);
  await h.sync(items);
  assert.equal(h.listeners.length,2);
  const live=h.sent('derivatives_stream')[2];
  assert.notEqual(live.revision,id.revision);
  h.listeners[1].emit({...live,state:'live'});
  assert.equal(h.feed.stream.book.sample(T,{}).length,1);
  assert.ok(h.feed.stream.book.coverage(T,h.feed.end()).gaps);
  await h.sync(selected());
  assert.ok(h.listeners[1].off);
  assert.equal(h.sent('derivatives_stream').at(-1).active,false);
  assert.deepEqual(h.feed.stream.book.sample(T,{}),[]);
  assert.equal(h.scheduled.size,0);
});

test('late listener registration is disposed and never starts an orphan stream',async()=>{
  const wait=Promise.withResolvers();
  const h=harness({subscribe:()=>wait.promise});
  await h.sync(selected('events'));
  h.feed.stop();
  wait.resolve();
  await h.tick();
  assert.ok(h.listeners[0].off);
  assert.ok(!h.sent('derivatives_stream').some(s=>s.active));
  assert.equal(h.scheduled.size,0);
});

test('a failed stream can be retried without resetting independent requests',async()=>{
  let count=0;
  const h=harness({open:()=>{if(++count===1)throw Error('连接超时');}});
  await h.sync(selected('events','distribution','funding'));
  assert.equal(h.feed.error('distribution',{}),'连接超时');
  assert.ok(h.listeners[0].off);
  h.feed.retry();
  await h.tick();
  const id=h.sent('derivatives_stream').at(-1);
  h.listeners[1].emit({...id,state:'live'});
  assert.equal(h.feed.stream.state,'live');
  assert.ok(!h.feed.error('events',{}));
  assert.equal(h.requests('funding').length,1);
  h.feed.stop();
});
