import assert from 'node:assert/strict';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {withDesktop,until} from './session.mjs';

const exe=resolve(process.argv[2]||'src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-indicators-'));
const settings=join(profile,'settings.json');
const config={version:3,watchlist:['BTC','ETH'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
 rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}};
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings,CRYPTO_COIN_TOOL_FAIL_NOTIFICATION:'1'};
const tools=['swing','channel','zone','trend'];
await writeFile(settings,JSON.stringify(config));
async function check(app,restart){
  const {invoke,click,evaluate,command}=app;
  const wait=(expr,label)=>until(()=>evaluate(expr),label);
  const exists=selector=>wait("!!document.querySelector('"+selector+"')",selector);
  const shot=async name=>{
    if(!process.env.TICK_CHART_SHOTS)return;
    const {data}=await command('Page.captureScreenshot');
    await writeFile(join(process.env.TICK_CHART_SHOTS,name+'.png'),Buffer.from(data,'base64'));
  };
  const escape=async()=>{for(const type of ['keyDown','keyUp'])await command('Input.dispatchKeyEvent',{type,key:'Escape',code:'Escape',windowsVirtualKeyCode:27});};
  const toggle=k=>click('[data-indicator="'+k+'"]');
  const param=(k,name,v)=>evaluate("(()=>{const i=document.querySelector('[data-indicator-row="+k+"] input[name="+name+"]');i.value="+v+";i.dispatchEvent(new Event('change'));return i.valueAsNumber})()");
  const tab=n=>click('.indicator-panel nav button:nth-child('+n+')');
  // The legacy demo candles have identical adjacent wick highs at reversals.
  // Use strict alternating pivots to also verify that each renderer paints a path.
  const fixture=async()=>{
    const bars=Array.from({length:29},(_,i)=>({time:(i+520000)*3600,open:100,close:100,volume:1,
      high:i%4===1?102+i*.001:101,low:i%4===3?98-i*.001:99}));
    const requests=tools.map(key=>({key,id:key,version:1,params:key==='channel'?{window:4}:{left:1,right:1}}));
    const results=await invoke('chart_calculate',{series:'fixture',interval:'1h',volume:true,bars,daily:[],
      visible:[0,bars.length],history:true,requests});
    for(const key of tools){
      assert.ok(results[key].series.resistance.at(-1)>100,key);
      assert.ok(results[key].series.support.at(-1)<100,key);
    }
    const lines=await evaluate(`(async()=>{
      const {drawMain}=await import('./chart/renderers/series.mjs');
      const {registry}=await import('./chart/indicators/registry.mjs');
      const paths={};
      for(const [key,output] of Object.entries(${JSON.stringify(results)})){
        const row={item:{spec:registry.get(key)},output};
        const strokes=[];
        drawMain(null,(_,name,attrs)=>{if(attrs['data-line'])strokes.push(attrs.d)},row,
          {x:i=>i*9,y:p=>p,step:9},{start:0,end:29});
        paths[key]=strokes;
      }
      return paths;
    })()`);
    for(const k of tools){
      assert.equal(lines[k].length,2);assert.ok(lines[k].every(path=>path.startsWith('M')&&!path.includes('NaN')));
    }
  };
  await invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
  await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');
  await exists('#chart-readout em');
  try{
    if(restart){
      await exists('[data-indicator-line=channel]');
      await click('#chart-indicators');
      assert.equal(await evaluate("document.querySelector('[data-indicator=swing]').checked"),false);
      assert.equal(await evaluate("document.querySelector('[data-indicator-row=channel] input[name=window]').valueAsNumber"),10);
      assert.equal(await evaluate("document.querySelector('[data-indicator-row=trend] input[name=left]').valueAsNumber"),4);
      assert.equal((await invoke('indicator_list')).rules[0].active,false);
      return;
    }
    await fixture();await app.startCounts();await app.counts();
    const session=()=>invoke('demo_chart_state',{restore:false});
    const start=await session();
    await click('#chart-indicators');
    for(const k of tools)await toggle(k);
    for(const k of tools)await exists('[data-indicator-line='+k+']');
    assert.equal(await param('channel','window',10),10);
    assert.equal(await param('channel','window',-1),10);
    assert.equal(await param('trend','left',4),4);
    await param('zone','tolerance',1);
    await click('[data-indicator-row=zone] button:last-child');
    await delay(250);await shot('indicator-panel');
    assert.equal((await invoke('chart_file',{kind:'indicators'})).zone.params.tolerance,.2);
    const preferences=await invoke('chart_file',{kind:'indicators'});
    await click('[data-guide-help=channel]');
    assert.match(await evaluate("document.querySelector('.guide-values').innerText"),/回看 10/);
    await escape();
    assert.equal(await evaluate("document.activeElement.dataset.guideHelp"),'channel');
    assert.equal(await evaluate("document.querySelector('[data-indicator=channel]').checked"),true);
    assert.equal(await session(),start);
    assert.deepEqual(await app.counts(),{requests:0,calculations:0});
    await app.stopCounts();
    await escape();
    await wait("document.querySelector('.chart-popup').hidden",'Esc 关闭指标浮层');
    await click('#chart-guide');
    await app.input('.guide-home input','Supertrend');
    await click('[data-guide-topic=supertrend]');
    await exists('.guide-detail figure svg');
    await shot('chart-guide');
    await click('.popup-back');
    assert.equal(await evaluate("document.querySelector('.guide-home input').value"),'Supertrend');
    await escape();
    assert.deepEqual(await invoke('chart_file',{kind:'indicators'}),preferences);
    await exists('[data-level=stop]:enabled');
    await shot('support');
    await click('#chart-inspect');await exists('.chart-popup article');await escape();
    await click('#chart-indicators');await toggle('swing');
    await toggle('pivot');await tab(2);
    for(const k of ['ma1','ema2','supertrend','boll'])await toggle(k);
    await tab(3);await toggle('macd');
    assert.equal(await evaluate("document.querySelector('#chart-macd').ariaPressed"),'false');
    await toggle('macd');await param('macd','fast',9);
    for(const k of ['rsi','kdj','atr'])await toggle(k);
    await tab(4);await toggle('vpvr');await toggle('vwap');await escape();
    for(const k of ['pivot','ma1','ema2','supertrend','boll','vpvr','vwap'])await exists('[data-indicator-line='+k+']');
    await exists('[data-indicator-pane] path');
    await click('#chart-out');await delay(300);await shot('combined');
    await exists('[data-vpvr-label]');
    const bin=await evaluate(`(()=>{
      const bars=[...document.querySelectorAll('[data-vpvr-bin]')];
      const peak=bars.reduce((a,b)=>a.width.baseVal.value>=b.width.baseVal.value?a:b);
      const bounds=peak.getBoundingClientRect();
      return {x:bounds.right-12,y:bounds.top+bounds.height/2};
    })()`);
    await command('Input.dispatchMouseEvent',{type:'mouseMoved',...bin});
    await exists('#chart-hover [data-vpvr-tip]');
    assert.match(await evaluate("document.querySelector('#chart-hover [data-vpvr-tip]').textContent"),/估算量.*ETH.*%/);
    assert.equal(await evaluate("document.querySelector('svg [data-vpvr-tip]')"),null);
    await shot('vpvr-hover');
    await click('#chart-layers summary');await click('#chart-layers [name=hover]');await escape();
    await command('Input.dispatchMouseEvent',{type:'mouseMoved',...bin});
    await exists('svg [data-vpvr-tip]');
    assert.match(await evaluate("document.querySelector('svg [data-vpvr-tip]').textContent"),/估算量.*ETH.*%/);
    assert.equal(await evaluate("document.querySelector('#chart-hover').hidden"),true);
    await click('#chart-inspect');
    assert.equal(await evaluate("document.querySelectorAll('.vpvr-details tbody tr').length"),24);
    assert.equal(await evaluate("document.querySelectorAll('.vpvr-details .vpvr-peak').length"),1);
    assert.equal(await evaluate("document.querySelector('[data-vpvr-tip]')"),null);
    await escape();
    await click('#chart-conditions');await click('.condition-panel nav button:nth-child(2)');
    await click('#condition-save');
    await exists('[data-condition-id]');
    const [entry]=(await invoke('indicator_list')).rules;
    assert.equal(entry.condition.symbol,'ETHUSDT');assert.equal(entry.active,true);
    await click('.condition-actions button:nth-of-type(2)');
    await until(async()=>!(await invoke('indicator_list')).rules[0].active,'暂停');
    await escape();await click('#chart-indicators');await tab(2);
    await param('supertrend','period',8);
    assert.equal((await invoke('indicator_list')).rules[0].condition.params.period,10);
    assert.equal(JSON.parse(await readFile(settings)).version,3);
  }catch(e){await shot('failed');throw e;}
}
try{
  for(const restart of [false,true])await withDesktop(exe,profile,env,app=>check(app,restart));
  const bad=join(profile,'chart-indicators.json'),future=join(profile,'indicator-alerts.json');
  await writeFile(bad,'{');await writeFile(future,'{"version":99,"data":{}}');
  await withDesktop(exe,profile,env,async({invoke,click,evaluate})=>{
    await invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
    await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');
    await until(()=>evaluate("!!document.querySelector('[data-level=stop]:enabled')"),'偏好损坏仍可看原现货方案');
    await click('#chart-indicators');
    await until(()=>evaluate("document.querySelector('.indicator-panel .chart-error')?.textContent.includes('保留原件')"),'偏好隔离');
    await click('#chart-conditions');
    await until(()=>evaluate("document.querySelector('.condition-panel .chart-error')?.textContent.includes('保留原件')"),'未来规则版本隔离');
    await click('#chart-conditions');
    assert.equal(await evaluate("document.querySelectorAll('[data-indicator-line]').length"),0);
    assert.equal(await evaluate("document.querySelector('#chart-market').value"),'spot');
    const symbol='ETHUSDT';
    await invoke('edit_rule',{edit:{type:'add',symbol,target:'95',kind:'buy'}});
    await invoke('demo_quote',{symbol,price:'94',stale:false});
    assert.equal((await invoke('alert_history'))[0].target,'95');
    await invoke('edit_watchlist',{edit:{type:'remove',symbol}});
    assert.equal((await invoke('list_watchlist')).length,1);
  });
  assert.equal(await readFile(bad,'utf8'),'{');
  assert.equal(await readFile(future,'utf8'),'{"version":99,"data":{}}');
  console.log('四种撑压、独立参数与重置、叠加、重启、原图层联动、指标提醒及参数冻结通过');
}finally{await rm(profile,{recursive:true,force:true,maxRetries:5});}
