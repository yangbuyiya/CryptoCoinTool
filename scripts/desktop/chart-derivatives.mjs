// Run against an isolated custom-protocol debug executable with demo fixtures.
import assert from 'node:assert/strict';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {until,withDesktop} from './session.mjs';

const exe=resolve(process.argv[2]),profile=await mkdtemp(join(tmpdir(),'tick-derivatives-'));
const settings=join(profile,'settings.json');
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings,CRYPTO_COIN_TOOL_FAIL_NOTIFICATION:'1'};
const keys=['events','distribution','oi','ratio','funding','heatmap'];
const file=join(profile,'chart-derivatives.json');
await writeFile(settings,JSON.stringify({version:3,watchlist:['BTC','ETH'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}}));
async function run(app,restart=false){
  const {evaluate,command,invoke,click}=app;
  const wait=(s,label)=>until(()=>evaluate(s),label);
  const node=s=>'document.querySelector("'+s+'")';
  const shot=async name=>{
    if(!process.env.TICK_CHART_SHOTS)return;
    const {data}=await command('Page.captureScreenshot');
    await writeFile(join(process.env.TICK_CHART_SHOTS,'contracts-'+name+'.png'),Buffer.from(data,'base64'));
  };
  const key=async(key,code)=>{for(const type of ['keyDown','keyUp'])await command('Input.dispatchKeyEvent',{type,key,code:key,windowsVirtualKeyCode:code});};
  const session=()=>invoke('demo_chart_state',{restore:false});
  const select=async(sel,value)=>{
    const was=await session();
    await evaluate('(()=>{const el='+node('#chart-'+sel)+';el.value="'+value+'";el.dispatchEvent(new Event("change"));})()');
    await until(async()=>await session()>was,'切换 '+sel+' '+value);
    await wait('!!'+node('#chart-readout em'),'行情');
  };
  const bar=node('#derivatives-bar');
  const map=node('.contract-map');
  async function inspectMap(events){
    // Test the actual painted pixels, including clipping and screen scale.
    const pts=await evaluate(`(()=>{
      const el=document.querySelector('.contract-map'),rect=el.getBoundingClientRect();
      const {width:w,height:h}=el,data=el.getContext('2d').getImageData(0,0,w,h).data;
      const out=[];
      for(let x=w-2;x>=0;x-=2)for(let y=1;y<h-1;y+=2){
        const a=data[(y*w+x)*4+3];
        if(${events} ? a>235 : a>28&&a<100){
          out.push({x:rect.left+x*rect.width/w,y:rect.top+y*rect.height/h});break;
        }
      }
      return out;
    })()`);
    const expected=events?'OKX 公开爆仓样本':'本地估算';
    let hit=false;
    for(const pos of pts.slice(0,80)){
      await command('Input.dispatchMouseEvent',{type:'mouseMoved',...pos});
      hit=await evaluate('new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve('+
        node('#chart-hover')+'.innerText.includes("'+expected+'")))))');
      if(hit)break;
    }
    assert.ok(hit,'在画布上命中'+expected);
    await shot(events?'hover-events':'hover-heat');
    for(const type of ['keyDown','keyUp'])await command('Input.dispatchKeyEvent',{type,key:'h',code:'KeyH',windowsVirtualKeyCode:72});
    await wait(node('.chart-popup')+'.innerText.includes("'+(events?'报告价':'距标记')+'")','悬浮命中详情');
    await shot(events?'events-snapshot':'heat-snapshot');
    await key('Escape',27);
    assert.equal(await evaluate('document.activeElement.closest("#chart-content")!==null'),true);
  }
  const heat=async()=>{
    await wait(map+'?.height>0 || !!'+node('#derivatives-bar .invalid'),'合约热图');
    const warnings=await evaluate('[...document.querySelectorAll("#derivatives-bar .invalid")].map(b=>b.title)');
    assert.deepEqual(warnings,[]);
    await wait(node('[data-contract-detail=heatmap]')+'.textContent.includes("UTC")','热图有效截止');
  };
  const memory=async()=>{
    await command('HeapProfiler.collectGarbage');
    const {usedSize}=await command('Runtime.getHeapUsage'),{jsEventListeners,nodes}=await command('Memory.getDOMCounters');
    return {heapMiB:+(usedSize/1048576).toFixed(2),jsEventListeners,nodes};
  };
  const report=async(mode,expected)=>{
    await delay(250);
    const sample=await evaluate(`(()=>{
      const btn=document.querySelector('#chart-reset'),plot=document.querySelector('#chart-plot'),times=[];
      for(let i=0;i<24;i++){
        const t=performance.now();btn.click();plot.getBoundingClientRect();
        if(i>=4)times.push(performance.now()-t);
      }
      return {medianMs:+times.sort((a,b)=>a-b)[10].toFixed(2),bars:+plot.dataset.buffer};
    })()`);
    const {result}=await command('Profiler.takePreciseCoverage');
    const calls=(file,name)=>result.find(s=>s.url.endsWith('/derivatives/'+file+'.mjs'))?.functions
      .find(f=>f.functionName===name)?.ranges[0]?.count||0;
    const counters={requests:calls('service','fetchSeries'),streams:calls('stream','send'),models:calls('service','runModel')};
    const data={mode,...sample,...await memory(),...counters};
    console.log(JSON.stringify(data));
    assert.equal(sample.bars,800);assert.deepEqual(Object.values(counters),expected);return data;
  };
  const panel=async()=>{
    await click('#chart-indicators');
    await click('.indicator-panel nav button:nth-child(5)');
  };
  const configure=ids=>evaluate(`(async()=>{
    const {prefs}=await import('./chart/derivatives/preferences.mjs');
    for(const id of ${JSON.stringify(keys)}){
      const item=prefs.items[id],on=${JSON.stringify(ids)}.includes(id);
      if(item.on!==on)prefs.set(id,on,item.params);
    }
    await prefs.saved();
  })()`);
  try{
    await invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
    await invoke('demo_quote',{symbol:'BTCUSDT',price:'100',change:'1',stale:false});
    await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');
    await wait('!!'+node('#chart-readout em'),'打开看板');
    assert.equal(await evaluate(bar+'.hidden'),true);
    await panel();
    assert.deepEqual(await evaluate('[...document.querySelectorAll(".indicator-panel nav button")].map(x=>x.innerText)'),['撑压线','主图','副图','量能','合约']);
    assert.equal(await evaluate('document.querySelectorAll("[data-contract]:checked").length'),restart?6:0);
    if(!restart)assert.equal(await evaluate('document.querySelectorAll("[data-contract]:disabled").length'),6);
    await key('Escape',27);
    await select('market','okxLast');
    const first=await session();
    if(restart){await heat();return;}
    assert.equal(await evaluate('innerWidth'),800);
    await app.startCounts();
    await report('off',[0,0,0]);
    await panel();
    await click('[data-contract-row=heatmap] summary');
    await click('[data-contract=heatmap]');
    await heat();
    await evaluate(node('[data-contract-row=heatmap]')+'.scrollIntoView({block:"end"})');
    await shot('settings');
    await key('Escape',27);
    assert.equal(await evaluate('document.activeElement.id'),'chart-indicators');
    assert.equal(await session(),first);
    await report('heatmap',[2,0,1]);
    await configure(keys);
    await wait(node('[data-contract-detail=events]')+'.innerText.includes("条")','公开样本接收');
    await wait(node('[data-contract-detail=funding]')+'.innerText.includes("预测")','预测费率');
    await heat();await report('all',[4,1,0]);await app.stopCounts();
    assert.equal(await session(),first);
    await shot('all');
    await inspectMap(false);
    await inspectMap(true);
    for(const [i,text] of ['报告价','未知','相邻历史样本变化','净多人数','结算','参考标记价'].entries()){
      if(i===0)await click('[data-contract-detail=events]');
      else await click('.contract-detail nav button:nth-child('+(i+1)+')');
      await wait(node('.contract-detail')+'.innerText.includes("'+text+'")',keys[i]);
      await shot(keys[i]);
    }
    await key('Escape',27);
    await panel();
    await click('[data-contract=events]');await key('Escape',27);
    assert.equal(await evaluate(node('[data-contract-detail=distribution]')+'.textContent.includes("条")'),true);
    await configure(keys);
    await click('#chart-guide');
    await click('.guide-home nav button:nth-child(6)');
    await wait(node('.guide-home')+'.innerText.includes("清算热力图")','合约指南');
    await shot('guide');await key('Escape',27);
    await click('#chart-indicators');await click('.indicator-panel nav button:nth-child(4)');
    await click('[data-indicator=vpvr]');await key('Escape',27);
    await wait('!!'+node('[data-indicator-line=vpvr]'),'量价分布');
    await shot('vpvr');
    await click('#chart-in');await heat();
    await click('#chart-reset');await heat();
    const coords=await evaluate(`(()=>{const r=document.querySelector('#chart-plot').getBoundingClientRect();
      return {x:r.x+r.width*.2,y:r.y+80};})()`);
    for(const [type,dx] of [['mousePressed',0],['mouseMoved',300],['mouseReleased',300]])
      await command('Input.dispatchMouseEvent',{type,x:coords.x+dx,y:coords.y,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1});
    await wait('!'+node('#chart-back')+'.hidden','回看');await delay(600);await heat();
    await click('[data-contract-detail=events]');
    await wait(node('.contract-detail')+'.textContent.includes("回看截止")','历史截止');
    await shot('history');await key('Escape',27);await click('#chart-back');
    await heat();
    await select('market','okxMark');await heat();
    await click('[data-contract-detail=heatmap]');await shot('mark');await key('Escape',27);
    assert.equal(await evaluate('!!'+node('[data-indicator-line=vpvr]')),false);
    for(const interval of ['1m','5m','15m','30m','4h','1d','1w','1M','1h']){
      await select('interval',interval);await heat();
      assert.equal(await evaluate('document.querySelectorAll(".contract-map").length'),1);
    }
    await select('pair','BTCUSDT');await heat();
    await click('[data-contract-detail=oi]');
    await wait(node('.contract-detail')+'.innerText.includes("BTC-USDT-SWAP")','更换合约');
    await key('Escape',27);
    await click('#chart-minimize');await until(async()=>await session()===null,'隐藏释放');
    await wait('!'+map,'隐藏移除画布');
    await invoke('demo_chart_state',{restore:true});await heat();
    await configure([]);await delay(350);
    const before=await memory(),id=await session();
    console.log('idle',JSON.stringify(before));
    for(let i=1;i<=30;i++){
      await configure(keys);await heat();await configure([]);
      await wait('!'+map+' && '+bar+'.hidden','全关');
      if(i%10===0){
        await delay(300);const sample=await memory();console.log(JSON.stringify({i,...sample}));
        assert.ok(sample.jsEventListeners<=before.jsEventListeners+5);
        assert.ok(sample.heapMiB<before.heapMiB+5);
      }
    }
    assert.equal(await session(),id);
    await configure(keys);await heat();await select('market','spot');
    assert.equal(await evaluate(bar+'.hidden && !'+map),true);
    await click('#rule-dialog [data-close]');
    await until(async()=>await session()===null,'关闭释放');
  }catch(error){
    await shot('error');
    console.error(await evaluate(bar+'.innerText+" "+[...'+bar+'.children].map(el=>el.title).join("；")'));
    throw error;
  }
}
try{
  await withDesktop(exe,profile,env,app=>run(app));
  const prefs=JSON.parse(await readFile(file,'utf8'));
  assert.ok(keys.every(k=>prefs.data[k].on));
  await withDesktop(exe,profile,env,app=>run(app,true));
  if(process.argv[3]){
    const original=await readFile(file,'utf8');
    await withDesktop(resolve(process.argv[3]),profile,env,async({click,invoke,evaluate})=>{
      await invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
      await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');
      await until(()=>evaluate('!!document.querySelector("#chart-readout em")'),'旧版回退看板');
      assert.equal(await evaluate('!!document.querySelector("#derivatives-bar")'),false);
      assert.equal(await evaluate('(async()=>!!(await window.__TAURI__.core.invoke("chart_file",{kind:"indicators"})).vpvr.on)()'),true);
    });
    assert.equal(await readFile(file,'utf8'),original);
  }
  console.log('六工具、独立偏好、历史截止、双市场、九周期、隐藏与重启通过');
}finally{await rm(profile,{recursive:true,force:true,maxRetries:10,retryDelay:300});}
