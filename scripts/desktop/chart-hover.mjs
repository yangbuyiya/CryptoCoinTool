import assert from 'node:assert/strict';
import {mkdtemp,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {until,withDesktop} from './session.mjs';

const exe=resolve(process.argv[2]||'src-tauri/target/debug/tick-chart-qa.exe');
const dir=await mkdtemp(join(tmpdir(),'tick-hover-')),settings=join(dir,'settings.json');
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings,CRYPTO_COIN_TOOL_FAIL_NOTIFICATION:'1'};
await writeFile(settings,JSON.stringify({
  version:3,watchlist:[{exchange:'binance',base:'ETH',quote:'USDT',symbol:'ETHUSDT'}],
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}
}));

async function run(app,restart){
  const {invoke,click,evaluate,command}=app;
  const wait=(expr,label)=>until(()=>evaluate(expr),label);
  const key=async(code,n)=>{
    for(const type of ['keyDown','keyUp'])await command('Input.dispatchKeyEvent',{type,key:code==='KeyH'?'h':code,code,windowsVirtualKeyCode:n});
  };
  const escape=()=>key('Escape',27);
  const shot=async name=>{
    if(!process.env.TICK_CHART_SHOTS)return;
    const {data}=await command('Page.captureScreenshot',{format:'png'});
    await writeFile(join(process.env.TICK_CHART_SHOTS,'hover-'+name+'.png'),Buffer.from(data,'base64'));
  };
  const canvas=()=>evaluate(`(()=>{
    const r=document.querySelector('#chart-plot svg').getBoundingClientRect(),c=document.querySelector('#structure-clip rect');
    return {x:r.x+8,y:r.y+1,width:c.width.baseVal.value,height:c.height.baseVal.value,bottom:r.bottom-26};
  })()`);
  const point=(r,x,y)=>({x:r.x+r.width*x,y:r.y+r.height*y});
  const mouse=(type,p,opts={})=>command('Input.dispatchMouseEvent',{type,...p,...opts});
  const read=()=>evaluate(`(()=>{
    const el=document.querySelector('#chart-hover'),r=el.getBoundingClientRect(),g=document.querySelector('#chart-plot').getBoundingClientRect();
    const text=s=>el.querySelector(s)?.textContent;
    return {visible:!!r.width,text:el.innerText,price:Number(text('.hover-price b')),time:text('time'),ohlc:text('.hover-ohlc'),
      inside:r.left>=g.left&&r.top>=g.top&&r.right<=g.right&&r.bottom<=g.bottom,rect:[r.left,r.top,r.right,r.bottom],
      axis:document.querySelector('#chart-price').textContent,header:document.querySelector('#chart-readout').textContent};
  })()`);
  const move=async p=>{
    await mouse('mouseMoved',p);
    await evaluate('new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))');
    return read();
  };
  const toggle=async()=>{
    await click('#chart-layers summary');await click('#chart-layers [name=hover]');await escape();
  };
  const ready=()=>wait("!!document.querySelector('#chart-plot [data-time]') && !!document.querySelector('#chart-layers [name=hover]:enabled')",'图表和偏好加载');
  await invoke('demo_quote',{symbol:'ETHUSDT',price:'100',change:'1',stale:false});
  await click('[data-symbol=ETHUSDT] .quote-row');await click('#chart-tab');
  await ready();
  await wait("innerWidth===800 && !!document.querySelector('#chart-readout em')",'800 像素普通看板');
  let r=await canvas();
  if(restart){
    assert.equal(await evaluate("document.querySelector('#chart-layers [name=hover]').checked"),false);
    const state=await move(point(r,.4,.45));
    assert.equal(state.visible,false);assert.doesNotMatch(state.header,/形成中/);
    await toggle();
    assert.equal((await move(point(r,.4,.45))).visible,true);
    return;
  }
  async function corners(){
    for(const x of [.025,.975])for(const y of [.05,.95]){
      const p=point(r,x,y),s=await move(p);
      assert.ok(s.visible&&s.inside,JSON.stringify(s));
      const [left,top,right,bottom]=s.rect;
      assert.ok(p.x<left||p.y<top||p.x>right||p.y>bottom);
      assert.match(s.text,/指针价/);assert.ok(s.price>0);
    }
  }
  try{
    await corners();
    const a=await move(point(r,.4,.7)),b=await move(point(r,.4,.3));
    assert.equal(a.time,b.time);assert.equal(a.ohlc,b.ohlc);assert.equal(a.axis,b.axis);assert.ok(a.price<b.price);
    assert.match(a.text,/已收盘/);assert.match(a.text,/ETH/);assert.match(a.text,/振幅/);
    await shot('dark');
    const c=await move(point(r,.75,.3));
    assert.notEqual(c.time,b.time);
    const pane=await move({x:point(r,.75,.3).x,y:r.bottom});
    assert.equal(c.time,pane.time);assert.doesNotMatch(pane.text,/指针价/);
    const blank=await move({x:r.x-5,y:r.y+40});
    assert.ok(blank.price>0);assert.equal(blank.ohlc,undefined);
    const live=await move(point(r,.975,.38));
    assert.match(live.text,/形成中|待确认/);assert.match(live.text,/当前/);
    assert.equal((await move({x:2,y:2})).visible,false);
    await app.startCounts();await app.counts();
    await evaluate(`new Promise(done=>requestAnimationFrame(()=>{
      const svg=document.querySelector('#chart-plot svg'),r=svg.getBoundingClientRect();
      for(let i=0;i<120;i++)svg.dispatchEvent(new PointerEvent('pointermove',{clientX:r.x+120+i,clientY:r.y+60}));
      requestAnimationFrame(()=>done(true));
    }))`);
    const {result}=await command('Profiler.takePreciseCoverage');
    const calls=(file,name)=>result.filter(s=>s.url.endsWith(file)).flatMap(s=>s.functions)
      .filter(f=>f.functionName===name).reduce((sum,f)=>sum+f.ranges[0].count,0);
    assert.equal(calls('/chart/hover/card.mjs','show'),1);
    for(const [file,name] of [['/trend-page.mjs','fetchHistory'],['/generated/trend-engine.mjs','analyzeHourly'],
      ['/chart/indicators/engine.mjs','batch'],['/chart/derivatives/service.mjs','request'],
      ['/chart/derivatives/service.mjs','calculate']])assert.equal(calls(file,name),0,name);
    await app.stopCounts();
    await click('#chart-indicators');await click('[data-indicator=channel]');await escape();
    await wait("!!document.querySelector('[data-indicator-line=channel] [data-line=support]')",'动态撑压线');
    const support=await evaluate(`(()=>{
      const s=document.querySelector('[data-indicator-line=channel] [data-line=support]');
      const p=s.getPointAtLength(s.getTotalLength()*.7),r=s.ownerSVGElement.getBoundingClientRect();
      return {x:r.x+p.x,y:r.y+p.y};
    })()`);
    const line=await move(support);
    assert.match(line.text,/动态撑压线.*支撑/s);
    await shot('support');await key('KeyH',72);
    await wait("document.querySelector('.chart-popup').innerText.includes('动态撑压线')",'H 展开命中快照');
    await escape();
    await click('#chart-fib');await click('#fib-new');
    assert.equal((await move(point(r,.5,.3))).visible,false);
    await escape();
    const start=point(r,.23,.6),end=point(r,.7,.6);
    await move(start);
    await mouse('mousePressed',start,{button:'left',buttons:1,clickCount:1});
    await mouse('mouseMoved',end,{button:'left',buttons:1});
    assert.equal((await read()).visible,false);
    await mouse('mouseReleased',end,{button:'left',buttons:0,clickCount:1});
    await wait("!document.querySelector('#chart-back').hidden",'拖动历史');
    await mouse('mouseWheel',start,{deltaX:0,deltaY:-120});
    for(const type of ['mousePressed','mouseReleased'])await mouse(type,start,{button:'left',clickCount:2});
    await wait("document.querySelector('#chart-back').hidden",'双击恢复');
    await click('[data-level=stop]:enabled');
    await wait("document.querySelector('#editor-dialog').open",'价签可点');
    await click('#cancel-rule');await ready();
    await evaluate("document.querySelector('#toggle-theme').click()");
    await click('#chart-focus');
    await wait("innerWidth>800 && document.documentElement.dataset.theme==='light'",'浅色专注');
    r=await canvas();await corners();await shot('focus-light');
    await click('#chart-focus');await wait("innerWidth===800",'还原');
    for(const [source,tag] of [['okxMark',/标记价.*无成交量/s],['okxLast',/最新价.*张/s],['spot',/Binance 现货/s]]){
      await evaluate("(()=>{const s=document.querySelector('#chart-market');s.value='"+source+"';s.dispatchEvent(new Event('change'))})()");
      await ready();
      await until(async()=>{
        r=await canvas();
        const s=await move(point(r,.41,.45));
        return tag.test(s.text);
      },source+' 市场和单位');
      await shot(source);
    }
    await toggle();
    await until(async()=>(await invoke('chart_file',{kind:'derivatives'})).hover===false,'独立记忆关闭状态');
    const off=await move(point(r,.25,.3));
    assert.equal(off.visible,false);assert.doesNotMatch(off.header,/形成中/);
    await key('KeyH',72);
    assert.equal(await evaluate("document.querySelector('.chart-popup').hidden"),true);
  }catch(error){await shot('failed');throw error;}
}
try{
  for(const restart of [false,true])await withDesktop(exe,dir,env,app=>run(app,restart));
  console.log('K 线悬浮卡桌面验证通过');
}finally{await rm(dir,{recursive:true,force:true,maxRetries:8});}
