import assert from 'node:assert/strict';
import {mkdtemp,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withDesktop,until} from './session.mjs';
import {windows} from './trend-check.mjs';
import {execFileSync} from 'node:child_process';

const exe=resolve(process.argv[2]||'src-tauri/target/debug/tick-chart-qa.exe');
const H=3600000;
const profile=await mkdtemp(join(tmpdir(),'tick-chart-life-'));
const settings=join(profile,'settings.json');
const config={version:2,watchlist:['BTC','ETH','SOL'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}};
await writeFile(settings,JSON.stringify(config));
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings};
await withDesktop(exe,profile,env,async app=>{
  const session=(restore=false)=>app.invoke('demo_chart_state',{restore});
  const setTime=clockMs=>app.invoke('demo_trend_feed',{outage:false,clockMs});
  const quote=(symbol,price)=>app.invoke('demo_quote',{symbol:symbol+'USDT',price:String(price),change:'1',stale:false});
  const size=w=>until(()=>app.evaluate('innerWidth==='+w),'尺寸 '+w);
  const start=Math.floor(Date.now()/H)*H;
  await setTime(start+120000);
  await quote('BTC',65000);await quote('ETH',100);
  await app.startCounts();
  await app.click('[data-symbol=ETHUSDT] .quote-row');
  await size(420);
  await app.click('#trend-tab');
  await until(()=>app.evaluate("!!document.querySelector('.trend-time')"),'趋势');
  await app.click('#chart-tab');await size(800);
  const ready=()=>until(()=>app.evaluate("!!document.querySelector('#chart-readout em') && !!document.querySelector('[data-level=tp1]:enabled')"),'盘中价格');
  await ready();
  const counts=await app.counts(true);
  assert.equal(counts.requests,1);assert.equal(counts.calculations,1);assert.ok(counts.draws>0);
  for(const [level,price] of [['tp1','98'],['tp2','95']]){
    await app.click('[data-level='+level+']');
    await size(340);assert.equal(await session(),null);
    await app.input('#rule-target',price);await app.click('#submit-rule');
    await size(800);await ready();
  }
  const id=await session();assert.ok(id>0);
  await app.click('#chart-minimize');
  await until(async()=> (await app.invoke('demo_window_state'))[0],'原生最小化');
  assert.equal(await session(),null);
  await delay(350);
  await app.counts(true);
  for(let i=1;i<=2;i++){
    await setTime(start+i*H+120000);
    await delay(1200);assert.equal(await session(),null);
  }
  await quote('BTC',65100);await quote('ETH',95);await quote('ETH',95);
  await until(async()=> (await app.invoke('demo_window_state'))[1].includes('65,100'),'任务栏更新');
  const records=await app.invoke('alert_history');
  assert.deepEqual(records.map(r=>r.target).sort(),['95','98']);
  const hidden=await app.counts(true);
  assert.deepEqual(hidden,{requests:0,calculations:0,draws:0,ticks:0});
  console.log({profile,hidden,records:records.map(r=>[r.target,r.price,r.delivery])});
  await session(true);
  const expected=new Date(start+2*H).toISOString().slice(0,16).replace('T',' ');
  await until(()=>app.evaluate("document.querySelector('#chart-close').textContent.includes('"+expected+"')"),'恢复补齐收盘');
  await ready();
  const resumed=await app.counts(true);
  assert.equal(resumed.requests,1);assert.equal(resumed.calculations,1);
  assert.equal(await session(),id+1);
  console.log({resumed});
  await app.stopCounts();
  const identity=process.env.TICK_CHART_ID || 'com.cryptocointool.chartqa';
  const notifications=windows('notifications',identity);
  for (const record of records){
    const uri=identity+'://record/'+record.ruleId+'/'+record.timeMs;
    const matching=notifications.filter(n=>n.launch===uri && n.action===uri);
    assert.equal(matching.length,1);
    assert.equal(record.delivery,'sent');
    assert.match(matching[0].body,/95\.00 USDT/);
    // Replay the exact action recorded by Windows through the single-instance entry.
    execFileSync(exe,[matching[0].action],{windowsHide:true,timeout:10000,env:{...process.env,...env}});
    const selector='#history [aria-current=true][data-record="'+record.ruleId+'-'+record.timeMs+'"]';
    await until(()=>app.evaluate("!!document.querySelector('"+selector+"')"),'通知定位 '+uri);
    await size(420);
    assert.equal(await session(),null);
    console.log('已定位',matching[0].title);
  }
  await app.click('#close-history');await size(800);await ready();
  await app.invoke('demo_trend_feed',{outage:true,clockMs:start+2*H+120000});
  await app.evaluate("(()=>{const s=document.querySelector('#chart-interval');s.value='15m';s.dispatchEvent(new Event('change'))})()");
  await until(()=>app.evaluate("!document.querySelector('#chart-retry').hidden"),'断流提示');
  assert.equal(await app.evaluate("document.querySelectorAll('.chart-levels button:enabled').length"),0);
  await setTime(start+2*H+120000);
  await app.click('#chart-retry');await ready();
  assert.match(await app.evaluate("document.querySelector('#chart-direction').textContent"),/^15 分钟/);
});
