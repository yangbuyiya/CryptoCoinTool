import assert from 'node:assert/strict';
import {mkdtemp,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {withDesktop,until} from './session.mjs';


const exe=resolve('src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-'));
const settings=join(profile,'settings.json');
const config={version:2,watchlist:['BTC','ETH','SHIB'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:true}};
await writeFile(settings,JSON.stringify(config));
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings};

await withDesktop(exe,profile,env,async app=>{
  const connected=outage=>app.invoke('demo_trend_feed',{outage,clockMs:Date.now()});
  await app.invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
  await app.click('[data-symbol=ETHUSDT] .quote-row');
  await app.click('#chart-tab');
  const stop=()=>app.evaluate("document.querySelector('[data-level=stop] strong')?.textContent");
  const initial=await until(stop,'首个止损');
  assert.equal(await app.evaluate("document.querySelector('#chart-layers input[name=signals]').checked"),false);
  await app.click('#chart-layers summary');await app.click('#chart-layers input[name=signals]');
  await app.click('#chart-layers summary');
  for(let i=0;i<8;i++)await app.click('#chart-out');
  const measure=()=>app.evaluate(`(()=>{
    const root=document.querySelector('#chart-plot');
    const times=[...root.querySelectorAll('[data-time]')].map(n=>Number(n.dataset.time));
    return {first:Math.min(...times),right:Math.max(...times),bars:times.length,buffer:+root.dataset.buffer,nodes:root.querySelectorAll('*').length};
  })()`);
  const pan=async(dx)=>{
    const mouse=(type,x)=>app.command('Input.dispatchMouseEvent',{type,x,y:210,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1});
    await mouse('mousePressed',110);await mouse('mouseMoved',110+dx);await mouse('mouseReleased',110+dx);
  };
  await connected(true);
  await pan(9000);
  await until(()=>app.evaluate("document.querySelector('#chart-older').textContent.includes('失败')"),'分页断流');
  const failed=await measure();
  await connected(false);await app.click('#chart-older');
  await until(async()=> (await measure()).buffer===1600,'重试');
  assert.equal((await measure()).right,failed.right);
  for(let i=0;i<6;i++){
    const prev=await measure();await pan(9000);
    await until(async()=> (await measure()).first<prev.first && await app.evaluate("document.querySelector('#chart-older').hidden"),'上一页');
    const info=await measure();
    assert.equal(info.buffer,2400);assert.ok(info.bars<=240 && info.nodes<1800);
    console.log(info);
  }
  assert.equal(await stop(),undefined);
  assert.match(await app.evaluate("document.querySelector('[data-turn]').dataset.turn"),/极值 .*已确认 .* UTC/);
  assert.deepEqual(await app.invoke('alert_history'),[]);
  await app.click('#chart-reset');
  assert.equal(await stop(),initial);assert.equal((await measure()).buffer,800);
});
