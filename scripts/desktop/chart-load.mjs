// Isolated demo profile. Timings are synchronous plot updates on a warmed WebView.
import assert from 'node:assert/strict';
import {mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withDesktop} from './session.mjs';

const exe=resolve(process.argv[2]||'src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-load-'));
const settings=join(profile,'settings.json');
await writeFile(settings,JSON.stringify({version:3,watchlist:['BTC','ETH'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}}));
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings,CRYPTO_COIN_TOOL_FAIL_NOTIFICATION:'1'};
try{
 await withDesktop(exe,profile,env,async app=>{
  const {invoke,evaluate,click,command}=app;
  const live=()=>invoke('demo_chart_state',{restore:false});
  const wait=(code,label)=>until(()=>evaluate(code),label);
  const ready=()=>wait("!!document.querySelector('#chart-readout em')",'实时看板');
  for(const symbol of ['ETHUSDT','BTCUSDT'])await invoke('demo_quote',{symbol,price:'100',change:'1',stale:false});
  await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');await ready();
  const begin=await live();
  const memory=async()=>{
    await command('HeapProfiler.collectGarbage');
    const {usedSize}=await command('Runtime.getHeapUsage'),{jsEventListeners,nodes}=await command('Memory.getDOMCounters');
    return {heapMiB:+(usedSize/1048576).toFixed(2),jsEventListeners,nodes};
  };
  const report=async mode=>{
    await delay(350);
    const sample=await evaluate(`(()=>{
      const btn=document.querySelector('#chart-reset'),plot=document.querySelector('#chart-plot');
      const times=[];
      for(let i=0;i<24;i++){
        const t=performance.now();btn.click();plot.getBoundingClientRect();
        if(i>=4) times.push(performance.now()-t);
      }
      return {medianMs:times.sort((a,b)=>a-b)[10],bars:+plot.dataset.buffer,lines:plot.querySelectorAll('[data-indicator-line]').length};
    })()`);
    assert.equal(sample.bars,800);assert.equal(await live(),begin);
    const result={mode,...sample,...await memory(),subscriptions:1};
    console.log(JSON.stringify(result));return result;
  };
  const open=()=>evaluate("document.querySelector('#chart-indicators').click()");
  const change=key=>evaluate("document.querySelector('[data-indicator="+key+"]').click()");
  const all=async on=>{
    await open();
    await evaluate(`(()=>{
      for(let i=1;i<=4;i++){
        document.querySelector('.indicator-panel nav button:nth-child('+i+')').click();
        for(const b of document.querySelectorAll('[data-indicator]')){
          if(!['macd','volume'].includes(b.dataset.indicator)&&b.checked!==${on})b.click();
        }
      }
      document.querySelector('.indicator-panel nav button').click();
    })()`);
    await open();
  };
  const disabled=await report('off');assert.equal(disabled.lines,0);
  await open();await change('channel');await open();
  assert.equal((await report('channel')).lines,1);
  await all(true);
  await wait("document.querySelectorAll('[data-indicator-line]').length===15",'全部主图');
  const warm=await report('all');
  let lastSession=begin;
  for(let i=1;i<=30;i++){
    await open();await change('channel');await change('channel');await open();
    const symbol=i%2?'BTCUSDT':'ETHUSDT';
    await evaluate("(()=>{const p=document.querySelector('#chart-pair');p.value='"+symbol+"';p.dispatchEvent(new Event('change'));})()");
    await until(async()=>await live()>lastSession,'新图表会话');
    await ready();
    await click('#chart-minimize');
    await until(async()=> (await invoke('demo_window_state'))[0]&&await live()===null,'最小化释放');
    await invoke('demo_chart_state',{restore:true});
    await until(async()=>!!await live(),'恢复订阅');
    await ready();lastSession=await live();
    await wait("document.querySelectorAll('[data-indicator-line]').length===15",'新会话完成计算');
    if(i%10===0){
      await delay(180);
      const current=await memory();
      console.log(JSON.stringify({i,...current,session:lastSession}));
      assert.ok(current.jsEventListeners<=warm.jsEventListeners+16,'监听数持续增加');
      assert.ok(current.heapMiB<warm.heapMiB+10,'堆未回落');
    }
  }
  await all(false);await delay(200);
  assert.equal(await evaluate("document.querySelectorAll('[data-indicator-line]').length"),0);
  await click('#rule-dialog [data-close]');
  await until(async()=>await live()===null,'关闭释放');
  await app.startCounts();await app.counts(true);await delay(1200);
  assert.deepEqual(await app.counts(true),{requests:0,calculations:0,draws:0,ticks:0});await app.stopCounts();
 });
}finally{await rm(profile,{recursive:true,force:true,maxRetries:5});}
