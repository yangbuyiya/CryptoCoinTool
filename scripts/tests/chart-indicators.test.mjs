import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readdir,readFile} from 'node:fs/promises';
import {setTimeout as delay} from 'node:timers/promises';
import {createEngine} from '../../ui/chart/indicators/engine.mjs';
import {restore,register,validate,registry,unavailable} from '../../ui/chart/indicators/registry.mjs';
import {linePath,readValues} from '../../ui/chart/renderers/series.mjs';

const input=()=>({items:restore(),layers:{macd:true,volume:true},view:{symbol:'BTCUSDT',source:'spot',interval:'1h'},
  bars:[{time:3600}],span:{start:0,end:1},history:false});
test('registry rejects duplicates, isolates unknown versions, invalid parameters and absent volume',()=>{
  assert.throws(()=>register([{id:'x'},{id:'x'}]));
  const bad=restore({ma1:{version:88,on:true},zone:{version:1,params:null,on:true},
    channel:{version:1,on:true,params:{window:10}}});
  assert.equal(bad.get('ma1').on,false);
  assert.equal(bad.get('zone').on,false);
  assert.equal(bad.get('channel').params.window,10);
  for(const p of [Infinity,NaN,-2,1.5,501])assert.ok(validate(registry.get('channel'),{window:p}));
  assert.ok(validate(registry.get('macd'),{fast:30,slow:12,signal:9}));
  assert.ok(unavailable(registry.get('vpvr'),{hasVolume:false}));
  assert.ok(unavailable(registry.get('pivot'),{interval:'1w'}));
  assert.ok(unavailable(registry.get('vwap'),{interval:'1d'}));
});
test('default chart does no new work, batches once, isolates failures and only recomputes changed lines',async()=>{
  const calls=[];
  const engine=createEngine({invoke:async (cmd,{requests})=>{
    calls.push(requests.map(r=>r.key));return Object.fromEntries(requests.map(r=>[r.key,r.key==='trend'?{error:'bad'}:{series:{value:[4]}}]));
  },redraw(){}});
  const ctx=input();
  engine.sync(ctx);await delay(90);assert.deepEqual(calls,[]);
  for(const k of ['swing','trend','zone','channel','vpvr'])ctx.items.get(k).on=true;
  engine.sync(ctx);engine.sync(ctx);await delay(90);
  assert.equal(calls.length,1);
  const rows=engine.sync(ctx);
  assert.equal(rows.find(r=>r.key==='trend').error,'bad');
  assert.ok(rows.find(r=>r.key==='zone').output);
  ctx.items.get('channel').params={window:10};
  ctx.items.get('swing').on=false;
  engine.sync(ctx);await delay(90);
  assert.deepEqual(calls[1],['channel']);
  ctx.span.end=0;engine.sync(ctx);await delay(90);
  assert.deepEqual(calls[2],['vpvr']);
  engine.retry('trend');engine.sync(ctx);await delay(90);
  assert.deepEqual(calls[3],['trend']);
  engine.clear();
});
test('registered test indicator needs no controller change, can be unloaded, late data ignored',async()=>{
  let done,count=0;
  const ctx=input();
  ctx.items=restore({},register([{id:'example',name:'示例',render:()=>true}]));
  const entry=ctx.items.get('example');entry.on=true;
  const engine=createEngine({invoke:(cmd,payload)=>{
    assert.deepEqual(payload.bars,ctx.bars);
    return new Promise(resolve=>{done=resolve;});
  },redraw(){count++;}});
  const [row]=engine.sync(ctx);await delay(90);
  done({example:{series:{value:[123]}}});await delay(1);
  assert.equal(count,1);assert.equal(row.item.spec.render(),true);
  assert.match(readValues([row],0,'',ctx.bars)[0],/123/);
  ctx.bars=[{time:7200}];engine.sync(ctx);await delay(90);engine.clear();
  done({example:{series:{value:[124]}}});await delay(5);assert.equal(count,1);
  entry.on=false;assert.deepEqual(engine.sync(ctx),[]);
});
test('missing values and trend reversals interrupt SVG paths',()=>{
  const d=linePath([12,null,null,8,9],i=>i,x=>x);
  assert.equal(d.match(/M/g).length,2);
  assert.doesNotMatch(d,/NaN|Infinity/);
});
const pure=source=>!/(?:tauri|reqwest|tokio|std::(?:fs|net)|account|desktop|widget_window|crate::(?:store|market|alerts))\b/.test(source);
test('math cannot import account, notification, network, storage or windows',async()=>{
  for(const invalid of ['use crate::account::Position','use reqwest::Client','use tauri::Window','use std::fs;'])assert.equal(pure(invalid),false);
  const dir='src-tauri/src/indicators/';
  for(const file of await readdir(dir))if(file.endsWith('.rs'))assert.ok(pure(await readFile(dir+file,'utf8')),file);
  for(const sub of ['indicators','renderers','drawings'])for(const file of await readdir('ui/chart/'+sub)){
    if(file.endsWith('.mjs'))assert.doesNotMatch(await readFile('ui/chart/'+sub+'/'+file,'utf8'),/\/account\/|fetch\(|new WebSocket/);
  }
});
