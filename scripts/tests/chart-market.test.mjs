import {test} from 'node:test';
import assert from 'node:assert/strict';
import {chartMarket,createMarketStores,marketTitle,allowedLayers} from '../../ui/chart/market.mjs';
import {loadDaily,loadPrefix} from '../../ui/chart/market-daily.mjs';
import {createChartController,chartStatus} from '../../ui/chart-controller.mjs';
import {createPager} from '../../ui/chart-history.mjs';
import {shiftTime} from '../../ui/interval.mjs';

const H=3_600_000,D=24*H,now=100*D;
const flush=()=>new Promise(resolve=>setImmediate(resolve));
const binance='BTCUSDT',okx='BTC-USDT';
const mark=chartMarket(binance,'okxMark'),trade=chartMarket(binance,'okxLast');
const candles=(cursor,interval,count,volume)=>Array.from({length:count},(_,i)=>({
  time:shiftTime(cursor,interval,i-count)/1000,open:100+i,high:102+i,low:99+i,close:101+i,volume
}));
function batch(args,n=800){
  const {symbol,interval,beforeMs=now}=args;
  return {symbol,closedAtMs:beforeMs,serverTimeMs:now,candles:candles(beforeMs,interval,n,symbol===mark.symbol?null:42)};
}

test('four native series, two owners, one swap, volume and legacy layer preferences remain independent',()=>{
  const a=chartMarket(binance),b=chartMarket(okx),c=chartMarket(okx,'okxMark');
  assert.equal(new Set([a,b,trade,mark].map(v=>v.symbol)).size,4);
  assert.equal(c.symbol,mark.symbol);
  assert.notEqual(c.ownerSymbol,mark.ownerSymbol);
  assert.match(marketTitle(a),/Binance.*BTCUSDT/);
  assert.match(marketTitle(b),/OKX.*BTC-USDT/);
  assert.match(marketTitle(mark),/BTC-USDT-SWAP.*标记价.*无成交量/);
  assert.match(marketTitle(trade),/BTC-USDT-SWAP.*合约最新价/);
  assert.throws(()=>chartMarket(binance,'other'));
  const layers=Object.freeze({plans:true,volume:true,macd:true,alerts:true,signals:true,segments:true,strokes:true,centers:true});
  assert.deepEqual(Object.keys(allowedLayers(layers,mark)).filter(k=>allowedLayers(layers,mark)[k]),['macd']);
  assert.equal(allowedLayers(layers,trade).volume,true);
  assert.equal(allowedLayers(layers,a),layers);
  const markCandles=batch({...mark,interval:'1h'}).candles;
  assert.ok(markCandles.every(c=>c.volume===null));
});

test('late snapshots and spot quotes cannot replace a newer basis or owner, even after a round trip',async()=>{
  const requests=[],subscriptions=[],views=[];
  const stores=createMarketStores({
    spot:{exchangeNow:()=>now,peek:()=>null,read:async()=>({closedAtMs:now})},
    fetchHistory:args=>new Promise(resolve=>requests.push({args,resolve})),
    now:()=>now
  });
  const controller=createChartController({
    store:stores,visible:()=>true,windowVisible:async()=>true,
    subscribe:async args=>subscriptions.push(args),render:v=>views.push(v),
    schedule:()=>{},cancel:()=>{},now:()=>now
  });
  const show=async market=>{controller.show(market.ownerSymbol,'1h',market.source);await flush();};
  const stream=(session,price,volume)=>controller.receive({session,bar:{time:now/1000,close:price,eventMs:now+session,volume,closed:false}});
  await show(mark);await show(trade);await show(mark);
  assert.equal(requests.length,3);
  requests[0].resolve(batch(requests[0].args));
  requests[1].resolve(batch(requests[1].args));
  await flush();
  assert.equal(views.at(-1).entry,undefined);
  stream(1,11,null);stream(2,12,33);stream(3,13,42);
  assert.equal(views.at(-1).quote,undefined);
  stream(3,14,null);
  requests[2].resolve(batch(requests[2].args));await flush();
  assert.equal(views.at(-1).entry.candles.length,800);
  assert.deepEqual(views.at(-1).entry.result,{macd:[]});
  controller.quote([{symbol:binance,price:'99'},{symbol:mark.symbol,price:'88'}]);
  assert.equal(views.at(-1).quote.price,'14');
  controller.receive({session:3,bar:null});
  assert.match(chartStatus(views.at(-1)),/合约报价已过期/);
  stream(3,16,null);
  assert.equal(views.at(-1).quote.stale,false);
  await show(chartMarket(okx,'okxMark'));
  assert.equal(requests[3].args.owner,okx);
  assert.equal(views.at(-1).quote,undefined);
  controller.hide();
  const count=views.length;
  requests[3].resolve(batch(requests[3].args));await flush();
  assert.equal(views.length,count);
  assert.deepEqual(subscriptions.map(s=>s.symbol),[mark.symbol,null,trade.symbol,null,mark.symbol,null,mark.symbol,null]);
});

test('perpetual snapshots use eight separate LRU slots and pagination never merges into live data',async()=>{
  const spot={},calls=[];
  const stores=createMarketStores({spot,now:()=>now,fetchHistory:async args=>batch(args)});
  const first=stores.forChart({...mark,interval:'1h'});
  for(let i=0;i<8;i++)stores.forChart({...chartMarket('B'+i+'USDT','okxLast'),interval:'1h'});
  assert.notEqual(stores.forChart({...mark,interval:'1h'}),first);
  assert.equal(stores.forChart(chartMarket(okx)),spot);
  const live=await first.read(mark.symbol,'1h',()=>true);
  const view={...mark,interval:'1h',entry:live};
  const pager=createPager({load:assert.fail,visible:()=>true,changed:()=>{},analyze:assert.fail,
    call:async(name,args)=>{calls.push([name,args]);if(calls.length===1)throw Error('断网');return batch(args);}});
  await pager.older(view);
  assert.match(pager.state.error,/断网/);
  for(let i=0;i<3;i++)await pager.older(view);
  assert.deepEqual(calls[0],calls[1]);
  assert.ok(calls.every(([name,args])=>name==='chart_history'&&args.owner===binance&&args.symbol===mark.symbol));
  assert.equal(pager.state.candles.length,2400);
  assert.equal(pager.state.trimmed,true);
  assert.equal(live.candles.length,800);
  assert.equal(first.peek(mark.symbol,'1h'),live);
});

test('first perpetual history waits for chart_subscription, then forwards the exact active session',async()=>{
  let ready;
  const reads=[];
  const c=createChartController({
    store:createMarketStores({now:()=>now,fetchHistory:async args=>{reads.push(args);return batch(args);}}),
    visible:()=>true,windowVisible:async()=>true,
    subscribe:({symbol})=>symbol?new Promise(resolve=>ready=resolve):Promise.resolve(),
    render:()=>{},schedule:()=>{},cancel:()=>{},now:()=>now
  });
  c.show(binance,'1h','okxLast');await flush();
  assert.equal(reads.length,0);
  ready();await flush();
  assert.equal(reads.length,1);
  assert.equal(reads[0].session,1);
  c.show(binance,'1h','okxMark');await flush();
  c.hide();ready();await flush();
  assert.equal(reads.length,1);
});

test('daily bars and initial VWAP prefix use the exact source, support old pages and stop when hidden',async()=>{
  const view={...trade,interval:'1m',entry:{closedAtMs:now}};
  const calls=[];
  const load=async(name,args)=>{calls.push([name,args]);return batch(args);};
  const always=()=>true;
  const start=now-D+1300*60_000;
  const prefix=await loadPrefix(view,start/1000,always,load);
  assert.equal(prefix.length,1300);
  assert.equal(prefix[0].time*1000,now-D);
  assert.equal(prefix.at(-1).time*1000,start-60_000);
  assert.equal(calls.length,2);
  assert.ok(calls.every(([name,args])=>name==='chart_history'&&args.symbol===trade.symbol&&args.owner===binance));
  assert.deepEqual(await loadPrefix({...view,...mark},start/1000,always,assert.fail),[]);
  assert.deepEqual(await loadPrefix(view,now/1000,always,assert.fail),[]);
  let active=true;
  assert.deepEqual(await loadPrefix(view,start/1000,()=>active,async(...args)=>{active=false;return load(...args);}),[]);
  assert.equal(calls.length,3);
  const days=await loadDaily({...view,...mark,interval:'1h'},(now-40*D)/1000,always,load);
  assert.equal(days.length,41);
  assert.ok(days.every(d=>d.volume===null));
  assert.equal(days[0].time*1000,now-41*D);
  assert.equal(days.at(-1).time*1000,now-D);
  await loadDaily({...view,...chartMarket(okx),interval:'1d'},(now-90*D)/1000,always,load);
  assert.equal(calls.at(-1)[0],'hourly_history');
  await assert.rejects(loadDaily(view,(now-2*D)/1000,always,async(_,args)=>batch({...args,symbol:'bad'})),/不匹配/);
});

test('a new close reuses previous daily data and carries the evicted first bar into VWAP',async()=>{
  const at=now-12*H;
  const session=Promise.resolve(true);
  const entry=(time)=>({closedAtMs:now,candles:[{time:time/1000,volume:123}],result:{}});
  const view={...trade,interval:'1m',entry:entry(at),subscription:session};
  const first=await loadPrefix(view,at/1000,()=>true,async(_,args)=>batch(args));
  const days=await loadDaily(view,at/1000,()=>true,async(_,args)=>batch(args));
  const next={...view,entry:entry(at+60_000)};
  const continued=await loadPrefix(next,at/1000+60,()=>true,assert.fail);
  assert.equal(continued.length,first.length+1);
  assert.equal(continued.at(-1).volume,123);
  assert.deepEqual(await loadDaily(next,at/1000+60,()=>true,assert.fail),days);
  const fresh={...next,subscription:Promise.resolve(true)};
  const refetched=await loadPrefix(fresh,at/1000+60,()=>true,async(_,args)=>batch(args));
  assert.equal(refetched.at(-1).volume,42);
});
