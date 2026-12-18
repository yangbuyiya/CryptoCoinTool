import test from 'node:test';
import assert from 'node:assert/strict';
import {createPreferences} from '../../ui/chart/derivatives/preferences.mjs';
import {defaults,summary,toolIds,tools,validate} from '../../ui/chart/derivatives/settings.mjs';
import {distribution,eventBook} from '../../ui/chart/derivatives/events.mjs';
import {asOf,countdown,delta,nextFunding,oiKey,periodMs,rate,sampleText,statLines} from '../../ui/chart/derivatives/stats.mjs';

const expected={
  events:{direction:'全部',minimum:0,limit:50},
  distribution:{minutes:60,bins:24,minimum:0},
  oi:{unit:'张',period:'5m'},
  ratio:{period:'5m',baseline:true},
  funding:{count:30,countdown:true},
  heatmap:{hours:24,halfLife:6,mmr:.5,step:.25,direction:'全部',threshold:10,transparency:65,leverage:[10,25,50]}
};
const on=p=>toolIds.filter(id=>p.items[id].on);

// Simulate the chart_file boundary, including isolated copies and a slow disk.
function disk(initial={}){
  let data=structuredClone(initial),busy=false;
  const writes=[];
  return {writes,read:()=>structuredClone(data),async invoke(command,args){
    assert.equal(command,'chart_file');assert.equal(args.kind,'derivatives');
    if(!args.data)return structuredClone(data);
    assert.equal(busy,false,'Only one write may be in flight');
    busy=true;
    await new Promise(resolve=>setImmediate(resolve));
    data=structuredClone(args.data);writes.push(data);busy=false;
  }};
}

test('six stable tools have independent defaults, exact ranges and no shared leverage array',()=>{
  assert.deepEqual(toolIds,Object.keys(expected));
  for(const key of toolIds){
    assert.deepEqual(defaults(key),expected[key]);
    assert.equal(validate(key,defaults(key)),undefined);
    assert.ok(summary(key,defaults(key)).length);
    for(const [name,field] of Object.entries(tools[key].fields)){
      const invalid=field.choices?[[],[10,10],[99],null]:field.options?['invalid',null]:
        typeof field.value==='boolean'?[1,'false',null]:[NaN,Infinity,field.min-1,field.max*2,null];
      for(const bad of invalid)assert.ok(validate(key,{...defaults(key),[name]:bad}),key+'/'+name+' '+bad);
    }
  }
  const model=defaults('heatmap');
  model.leverage.push(100);
  assert.deepEqual(defaults('heatmap').leverage,[10,25,50]);
  assert.ok(validate('heatmap',{...model,mmr:1}));
  assert.equal(validate('heatmap',{...model,mmr:.99}),undefined);
  assert.ok(validate('distribution',{...defaults('distribution'),bins:4.5}));
  assert.equal(validate('events',{...defaults('events'),minimum:.01}),undefined);
});

test('each tool toggles alone or together, single reset only touches params, snapshots serialize and restart',async()=>{
  const store=disk(),prefs=createPreferences(store.invoke);
  assert.ok(prefs.set('oi',true,defaults('oi')));
  assert.equal(store.writes.length,0);
  await prefs.load();
  assert.equal(prefs.ready,true);assert.equal(prefs.hover,true);assert.deepEqual(on(prefs),[]);
  for(const key of toolIds){
    prefs.set(key,true,defaults(key));
    assert.deepEqual(on(prefs),[key]);
    prefs.set(key,false,defaults(key));
    assert.deepEqual(on(prefs),[]);
  }
  for(const key of toolIds)prefs.set(key,true,defaults(key));
  prefs.setHover(false);
  prefs.set('ratio',true,{period:'4H',baseline:false});
  prefs.set('oi',true,{unit:'USD',period:'1H'});
  const stable=structuredClone(prefs.items);
  assert.ok(prefs.set('oi',false,{unit:'BTC',period:'4H'}));
  assert.deepEqual(prefs.items,stable);
  prefs.reset('oi');
  assert.deepEqual(on(prefs),toolIds);
  assert.deepEqual(prefs.items,{...stable,oi:{on:true,params:defaults('oi')}});
  await prefs.saved();
  assert.equal(prefs.warning,'');assert.equal(store.writes.length,22);
  assert.deepEqual(store.writes[0],{events:{version:1,on:true,params:defaults('events')}});
  const restored=createPreferences(store.invoke);await restored.load();
  assert.deepEqual(restored.items,prefs.items);assert.equal(restored.hover,false);
  for(const key of toolIds)restored.set(key,false,restored.items[key].params);
  await restored.saved();
  assert.deepEqual(on(restored),[]);assert.equal(restored.hover,false);
});

test('unknown and invalid entries survive valid edits, unreadable settings block writes, failed save retries',async()=>{
  const unknown={version:2,on:true,params:{period:'new'}};
  const store=disk({oi:unknown,other:{future:true},events:{version:1,on:true,params:{minimum:-1}}});
  const prefs=createPreferences(store.invoke);await prefs.load();
  assert.deepEqual(on(prefs),[]);assert.deepEqual([...prefs.invalid].sort(),['events','oi']);
  prefs.setHover(false);await prefs.saved();
  assert.deepEqual(store.read().oi,unknown);assert.deepEqual(store.read().other,{future:true});
  let failRead=true,failWrite=true;
  const flaky=createPreferences(async(command,args)=>{
    if(failRead)throw Error('文件损坏，保留原件');
    if(args.data&&failWrite)throw Error('磁盘只读');
    return store.invoke(command,args);
  });
  await flaky.load();assert.match(flaky.warning,/保留原件/);assert.equal(flaky.ready,false);
  flaky.setHover(true);assert.ok(flaky.set('events',true,defaults('events')));
  await flaky.saved();assert.equal(store.writes.length,1);
  failRead=false;await flaky.retry();
  assert.equal(flaky.ready,true);assert.equal(flaky.hover,false);
  flaky.setHover(true);await flaky.saved();assert.match(flaky.warning,/磁盘只读/);
  assert.equal(store.read().hover,false);
  failWrite=false;await flaky.retry();
  assert.equal(store.read().hover,true);assert.equal(flaky.warning,'');
});

const minute=60000,day=1440*minute,t=Date.UTC(2026,11,18);
const row=(offset,price=100,size=1,side='long')=>({ts:t+offset,price,size,side});
const live=(frameId,rows)=>({state:'live',frameId,rows});

test('public samples sort by event time, keep same-ms fills, reject replay and filter at the historical cutoff',()=>{
  const book=eventBook();
  const packet=live('A',[row(4),row(4),row(2,101,2,'unknown'),row(3,101,4,'short'),row(5,-1),row(5,1,0),row(-day-1),row(minute+1)]);
  book.push(packet,t);book.push(packet,t+5);
  book.push(live('B',[row(4)]),t+6);
  assert.deepEqual(book.sample(t+6,{}).map(r=>r.ts-t),[2,3,4,4,4]);
  assert.deepEqual(book.sample(t+3,{}).map(r=>r.side),['unknown','short']);
  assert.deepEqual(book.recent(t+6,{direction:'多仓',limit:2}),[row(4),row(4)]);
  assert.equal(book.sample(t+6,{minimum:3,direction:'空仓'}).length,1);
  assert.equal(book.sample(t+6,{direction:'未知'}).length,1);
  assert.equal(book.sample(t+minute+3,{minutes:1}).length,3);
  assert.deepEqual(book.coverage(t,t+6),{spans:[[t,t+6]],truncated:false,gaps:false});
  book.push({state:'offline'},t+7);book.push(live('C',[]),t+12);
  assert.deepEqual(book.coverage(t,t+15),{spans:[[t,t+7],[t+12,t+15]],truncated:false,gaps:true});
  book.trim(t+day+20);
  assert.deepEqual(book.sample(t+6,{}),[]);
  assert.equal(eventBook().coverage(t,t+1).gaps,true);
});

test('bounded buffers signal truncation, reconnect history is capped, replay suppression expires',()=>{
  const book=eventBook(2);
  book.push(live('A',[row(1),row(2),row(3)]),t);
  assert.deepEqual(book.sample(t+10,{}),[row(2),row(3)]);
  assert.equal(book.coverage(t,t+10).truncated,true);
  assert.equal(book.coverage(t+2,t+10).truncated,false);
  book.push(live('A',[row(10001)]),t+10001);
  assert.deepEqual(book.sample(t+10001,{}),[row(3),row(10001)]);
  for(let i=0;i<260;i++){
    book.push({state:'offline'},t+10002+2*i);book.push(live(String(i),[]),t+10003+2*i);
  }
  assert.equal(book.coverage(t,t+20000).spans.length,256);
  assert.equal(book.coverage(t+10,t+20000).truncated,true);
});

test('distribution conserves counts and quantities at bin edges, unknown direction and tied peaks',()=>{
  const rows=[row(0,100,3),row(1,101,3),row(2,102,4,'short'),row(3,103,7,'unknown'),row(4,104,5,'short')];
  const {bins,peaks}=distribution(rows,4);
  assert.deepEqual(bins.map(b=>[b.long.size,b.short.size,b.unknown.size]),[[3,0,0],[3,0,0],[0,4,0],[0,5,7]]);
  assert.deepEqual(peaks.long,[bins[0],bins[1]]);assert.deepEqual(peaks.short,[bins[3]]);
  const totals=bins.flatMap(b=>[b.long,b.short,b.unknown]);
  assert.equal(totals.reduce((sum,b)=>sum+b.count,0),rows.length);
  assert.equal(totals.reduce((sum,b)=>sum+b.size,0),22);
  const flat=distribution([row(1),row(2)],24);
  assert.equal(flat.bins.length,1);assert.equal(flat.bins[0].long.count,2);
  assert.deepEqual(flat.peaks.short,[]);
  assert.deepEqual(distribution([],4),{bins:[],peaks:{long:[],short:[]}});
});

test('OI changes only compare adjacent samples of the selected unit',()=>{
  const a={ts:t,oi:100,oiCcy:8,oiUsd:200},b={ts:t+5*minute,oi:120,oiCcy:10,oiUsd:180};
  assert.deepEqual(['张','币','USD'].map(oiKey),['oi','oiCcy','oiUsd']);
  assert.deepEqual(['张','币','USD'].map(u=>delta([a,b],u,'5m')),[20,2,-20]);
  assert.equal(delta([a,{...b,oiCcy:null}],'币','5m'),undefined);
  for(const rows of [[],[a],[b,a],[a,a],[a,{...b,ts:t+10*minute}]])assert.equal(delta(rows,'张','5m'),undefined);
  assert.deepEqual(Object.values(periodMs),[5,15,30,60,240].map(v=>v*minute));
  assert.match(sampleText('oi',a,defaults('oi'),t+30000,true),/过期/);
});

test('history on a one-minute chart uses last known samples and expires after a missed five-minute update',()=>{
  const items=Object.fromEntries(['oi','ratio','funding'].map(key=>[key,{on:true,params:defaults(key)}]));
  const data={
    oiHistory:[{ts:t,oi:120},{ts:t+5*minute,oi:180}],
    ratio:[{ts:t,ratio:1.5},{ts:t+5*minute,ratio:1.6}],
    fundingHistory:[{ts:t+3*minute,realizedRate:-.0001}]
  };
  const at=offset=>statLines(items,key=>data[key],t+offset*minute);
  assert.equal(asOf(data.oiHistory,t-1),undefined);
  assert.ok(at(-1).every(line=>line.includes('未覆盖')));
  assert.match(at(2)[0],/OKX OI 120 张.*00:00:00 UTC/);
  assert.match(at(2)[1],/多空人数比 1\.5/);
  assert.match(at(2)[2],/未覆盖/);
  assert.match(at(3)[2],/已结算 -0\.01%/);
  assert.match(at(5)[0],/180 张.*00:05:00 UTC/);
  assert.match(at(10)[1],/过期/);
  items.ratio.on=false;assert.equal(at(10).length,2);
});

test('funding rates keep signs and separate actual from predicted, including settlement and interval changes',()=>{
  const hour=60*minute;
  assert.deepEqual([.0001,-.0002,0,null].map(rate),['+0.01%','-0.02%','0%','—']);
  const sample={ts:t,fundingRate:.0001,realizedRate:null,fundingTime:t+8*hour};
  const p=defaults('funding');
  assert.match(sampleText('funding',sample,p,t,true),/预测 \+0\.01%/);
  assert.match(sampleText('funding',sample,p,t,false),/已结算 —/);
  assert.equal(countdown(sample,t),'08:00:00');
  assert.equal(countdown({...sample,fundingTime:t+4*hour},t),'04:00:00');
  assert.equal(nextFunding({...sample,nextFundingTime:t+12*hour},t+8*hour),t+12*hour);
  assert.equal(countdown({...sample,settState:'processing'},t),'结算中');
  assert.equal(countdown({},t),'等待结算时间');
});
