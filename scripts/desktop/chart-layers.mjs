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

for(const restart of [false,true]) await withDesktop(exe,profile,env,async app=>{
  await app.invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
  if(restart){
    await until(()=>app.evaluate("document.body.dataset.showChange==='false'"),'自选涨跌幅偏好');
    assert.equal(await app.evaluate("getComputedStyle(document.querySelector('#watchlist .quote-notice')).display"),'none');
  }else{
    await app.invoke('set_display_prefs',{prefs:{showChange:false}});
  }
  await app.click('[data-symbol=ETHUSDT] .quote-row');
  await app.click('#chart-tab');
  const ready=()=>until(()=>app.evaluate("!!document.querySelector('#chart-readout em')"),'实时看板');
  await ready();
  assert.notEqual(await app.evaluate("getComputedStyle(document.querySelector('#chart-change')).display"),'none');
  const state=()=>app.evaluate("Object.fromEntries([...document.querySelectorAll('#chart-layers input')].map(b=>[b.name,b.checked]))");
  if(!restart){
    const prefs=await state();
    assert.ok(prefs.strokes && prefs.centers && !prefs.segments);
    await app.evaluate("document.querySelector('#chart-indicators').focus()");
    for(const type of ['keyDown','keyUp'])await app.command('Input.dispatchKeyEvent',{type,key:'Enter',code:'Enter',windowsVirtualKeyCode:13,text:type==='keyDown'?'\r':''});
    await until(()=>app.evaluate("!!document.querySelector('[data-indicator=zone]')"),'键盘打开指标');
    for(const type of ['keyDown','keyUp'])await app.command('Input.dispatchKeyEvent',{type,key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
    assert.equal(await app.evaluate("document.activeElement.id"),'chart-indicators');
    for(let i=0;i<6;i++)await app.click('#chart-out');
    assert.ok(await app.evaluate("!!document.querySelector('[data-structure=strokes]')"));
    assert.ok(await app.evaluate("!!document.querySelector('[data-center]')"));
    await app.startCounts();
    await app.counts();
    await app.click('#chart-layers summary');
    for(const key of ['centers','segments','volume','plans','macd'])await app.click('#chart-layers input[name='+key+']');
    assert.deepEqual(await app.counts(),{requests:0,calculations:0});
    await app.stopCounts();
    await until(async()=>!(await app.invoke('chart_layers')).macd,'偏好落盘');
    await app.evaluate("(()=>{const pair=document.querySelector('#chart-pair');pair.value='SHIBUSDT';pair.dispatchEvent(new Event('change'))})()");
    await until(()=>app.evaluate("document.querySelector('#chart-pair').value==='SHIBUSDT' && document.querySelector('#chart-readout em')"),'换币');
  }
  const saved=await state();
  assert.equal((await app.invoke('display_prefs')).showChange,false);
  assert.ok(saved.segments && !saved.centers && !saved.volume && !saved.plans && !saved.macd);
  assert.equal(await app.evaluate("document.querySelectorAll('[data-center],.chart-levels > *').length"),0);
  console.log({restart,saved});
});
