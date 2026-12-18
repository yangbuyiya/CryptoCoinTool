import assert from 'node:assert/strict';
import {mkdtemp,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {withDesktop,until} from './session.mjs';


const exe=resolve(process.argv[2] || 'src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-'));
const settings=join(profile,'settings.json');
const config={version:2,watchlist:['BTC','ETH','SHIB'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:true}};
await writeFile(settings,JSON.stringify(config));
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings};

await withDesktop(exe,profile,env,async app=>{
  const symbol='ETHUSDT',rules=()=>app.invoke('list_rules',{symbol});
  const quote=price=>app.invoke('demo_quote',{symbol,price,change:'1',stale:false});
  const wait=selector=>until(()=>app.evaluate('!!document.querySelector('+JSON.stringify(selector)+')'),selector);
  const count=n=>until(()=>app.evaluate("document.querySelectorAll('.chart-alerts > *').length==="+n),'铃铛 '+n);
  await quote('100');
  for(const target of ['95','95','98'])await app.invoke('edit_rule',{edit:{type:'add',symbol,target,kind:'buy'},confirmation:null});
  const open=async()=>{
    await app.click('[data-symbol=ETHUSDT] .quote-row');await app.click('#chart-tab');
    await wait('#chart-readout em');
    await until(()=>app.evaluate('innerWidth===800'),'回到看板');
  };
  await open();await count(2);
  await app.click('#chart-indicators');
  await app.click('[data-indicator=channel]');
  await app.click('#chart-indicators');
  await wait('[data-indicator-line=channel] path');
  await count(2);
  assert.equal(await app.evaluate("document.querySelector('.chart-alerts select').options.length"),3);
  await app.evaluate("(()=>{const s=document.querySelector('.chart-alerts select');s.value='2';s.dispatchEvent(new Event('change'))})()");
  await until(()=>app.evaluate('innerWidth===340'),'同价编辑器');
  await app.input('#rule-target','96');await app.click('#submit-rule');await count(3);
  assert.deepEqual((await rules()).map(r=>[r.id,r.target]),[[1,'95'],[2,'96'],[3,'98']]);
  const toggle=async()=>{
    await app.click('#chart-layers summary');await app.click('#chart-layers input[name=alerts]');await app.click('#chart-layers summary');
  };
  await toggle();await count(0);await toggle();await count(3);
  await quote('97');await count(2);
  assert.equal((await rules())[2].status,'triggered');
  await app.click('#rules-tab');await until(()=>app.evaluate('innerWidth===420'),'规则');
  const action=async(id,index)=>{
    const selector='#rules [data-id="'+id+'"] .tier-actions button:nth-child('+index+')';
    await wait(selector);await app.evaluate("document.querySelector('"+selector+"').click()");
  };
  await action(2,2);await until(async()=> (await rules())[1].status==='paused','暂停');
  await wait('#rules [data-id="2"][data-status=paused]');
  await action(2,3);await until(async()=> (await rules()).length===2,'删除');
  await app.click('#chart-tab');await count(1);
  await app.click('#rule-dialog [data-close]');await until(()=>app.evaluate('innerWidth===312'),'小窗');
  for(const type of ['remove','add'])await app.invoke('edit_watchlist',{edit:{type,symbol}});
  await quote('100');await open();await count(0);
  assert.equal((await rules())[0].status,'paused');
  await app.click('#rules-tab');await action(1,2);
  await until(async()=> (await rules())[0].status==='enabled','手动启用');
  await app.click('#chart-tab');await count(1);
  await wait('.chart-alerts [data-rule="1"][data-target="95"]');
  console.log('同价分组、单条改价、触发、暂停、删除、移出重加与手动启用通过');
});
