import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtemp,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {withDesktop,until} from './session.mjs';
import {windows} from './trend-check.mjs';

const exe=resolve(process.argv[2] || 'src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-origins-'));
const settings=join(profile,'settings.json');
const pair={exchange:'binance',base:'ETH',quote:'USDT',symbol:'ETHUSDT'};
await writeFile(settings,JSON.stringify({version:2,watchlist:[pair],rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[200,100]}}));
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings};
const quote=(app,price)=>app.invoke('demo_quote',{symbol:pair.symbol,price:String(price),change:'1',stale:false});
const rules=app=>app.invoke('list_rules',{symbol:pair.symbol});
const hour=Math.floor(Date.now()/3600000)*3600000;
let initial;
await withDesktop(exe,profile,env,async app=>{
  await app.invoke('demo_trend_feed',{outage:false,clockMs:hour+37*60000});
  await quote(app,100);
  await app.click('[data-symbol=ETHUSDT] .quote-row');
  await app.click('#chart-tab');
  for(const [key,price] of [['1h','104'],['15m','106']]){
    if(key==='15m')await app.evaluate("(()=>{let s=document.querySelector('#chart-interval');s.value='15m';s.dispatchEvent(new Event('change'))})()");
    await until(()=>app.evaluate("innerWidth===800 && !!document.querySelector('#chart-readout em') && document.querySelector('#chart-direction').innerText.startsWith(document.querySelector('#chart-interval').selectedOptions[0].textContent)"),key);
    await app.evaluate("(()=>{let s=document.querySelector('#chart-side');s.value='short';s.dispatchEvent(new Event('change'))})()");
    await app.click('[data-level=stop]');
    await until(()=>app.evaluate('innerWidth===340'),'编辑');
    assert.ok((await app.evaluate("document.querySelector('#editor-origin').textContent")).startsWith(key+' '));
    await app.input('#rule-target',price);
    await app.click('#submit-rule');
    await until(()=>app.evaluate('innerWidth===800'),'保存');
  }
  initial=await rules(app);
  await until(()=>app.evaluate("document.querySelectorAll('.chart-alerts > *').length===2"),'两档固定提醒');
  const line=()=>app.evaluate("document.querySelector('[data-level=stop] strong')?.textContent");
  const stop=await line();
  await app.invoke('demo_trend_feed',{outage:false,clockMs:hour+53*60000});
  await until(async()=> (await line()) && (await line())!==stop,'新收盘重算参考线');
  assert.deepEqual(await app.evaluate("[...document.querySelectorAll('.chart-alerts > *')].map(el=>el.dataset.target).sort()"),['104','106']);
  assert.deepEqual(await rules(app),initial);
  assert.deepEqual(initial.map(r=>[r.origin.interval,r.origin.closedAtMs]),[['1h',hour],['15m',hour+1800000]]);
  await app.click('#rules-tab');
  await until(()=>app.evaluate("document.querySelectorAll('#rules .rule-origin').length===2"),'两条来源');
});
await withDesktop(exe,profile,env,async app=>{
  assert.deepEqual(await rules(app),initial);
  await quote(app,105);
  assert.deepEqual((await rules(app)).map(r=>r.status),['triggered','enabled']);
  await quote(app,106);
  const history=await app.invoke('alert_history');
  assert.equal(history.length,2);
  const identity=process.env.TICK_CHART_ID || 'com.cryptocointool.chartqa';
  for(const row of history){
    const rule=initial.find(r=>r.id===row.ruleId);
    assert.deepEqual(row.origin,rule.origin);
    const uri=identity+'://record/'+row.ruleId+'/'+row.timeMs;
    const notification=await until(()=>windows('notifications',identity).find(n=>n.action===uri),'系统通知');
    execFileSync(exe,[notification.action],{windowsHide:true,timeout:10000,env:{...process.env,...env}});
    await until(()=>app.evaluate("document.querySelector('#history [aria-current=true] .rule-origin')?.textContent.startsWith('"+row.origin.interval+" ')"),'记录来源');
    console.log(row.origin.interval,row.origin.closedAtMs,row.target,row.price);
  }
});
