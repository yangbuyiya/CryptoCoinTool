import assert from 'node:assert/strict';
import {mkdtemp,readFile,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {until,withDesktop} from './session.mjs';

const executable=resolve(process.argv[2]||'src-tauri/target/debug/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-fibonacci-'));
const settings=join(profile,'settings.json'),sidecar=join(profile,'chart-drawings.json');
const env={CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings,CRYPTO_COIN_TOOL_FAIL_NOTIFICATION:'1'};
const symbol='ETHUSDT',mark='okx:mark:ETH-USDT-SWAP';
await writeFile(settings,JSON.stringify({
  version:2,watchlist:['BTC','ETH'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
  rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false},
}));

const run=fn=>withDesktop(executable,profile,env,async app=>{
  const wait=(expr,title)=>until(()=>app.evaluate(expr),title);
  const found=selector=>wait('!!document.querySelector('+JSON.stringify(selector)+')',selector);
  const ready=()=>wait("innerWidth===800 && !document.querySelector('#chart-fib').disabled && !!document.querySelector('#chart-plot [data-time]')",'主图就绪');
  const escape=async()=>{
    for(const type of ['keyDown','keyUp'])await app.command('Input.dispatchKeyEvent',{type,key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
  };
  const open=async(add=false)=>{
    await app.invoke('demo_quote',{symbol,price:'100',change:'1',stale:false});
    if(add)await app.invoke('edit_rule',{edit:{type:'add',symbol,target:'95',kind:'buy'},confirmation:null});
    await app.click('[data-symbol=ETHUSDT] .quote-row');
    await app.click('#chart-tab');await ready();
  };
  const select=async(id,value)=>{
    await app.evaluate("(()=>{const el=document.querySelector('#chart-"+id+"');el.value='"+value+"';el.dispatchEvent(new Event('change'))})()");
    await ready();
  };
  const saved=()=>app.invoke('chart_file',{kind:'drawings'});
  const get=async(key,check,title)=>until(async()=>{
    const line=(await saved())[key]?.[0];
    return line&&check(line)&&line;
  },title);
  const visible=()=>app.evaluate("document.querySelectorAll('#chart-plot [data-fib]').length");
  const coords=(x,y)=>app.evaluate("(()=>{const r=document.querySelector('#chart-plot svg').getBoundingClientRect(),c=document.querySelector('#structure-clip rect');return {x:r.x+8+Number(c.getAttribute('width'))*"+x+",y:r.y+1+Number(c.getAttribute('height'))*"+y+"}})()");
  const anchor=()=>app.evaluate("(()=>{const r=document.querySelector('circle[data-anchor=start]').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()");
  const mouse=(type,p,count=1)=>app.command('Input.dispatchMouseEvent',{type,...p,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:count});
  const point=async(p,count=1)=>{
    await mouse('mousePressed',p,count);
    await mouse('mouseReleased',p,count);
  };
  const begin=async()=>{
    await app.click('#chart-fib');await app.click('#fib-new');await found('#fib-message:not([hidden])');
  };
  const draw=async()=>{
    await begin();
    await point(await coords(.38,.65));await point(await coords(.71,.3));
    await found('[data-fib] path[data-ratio="38.2"]');
  };
  const action=name=>app.click('[data-fib-action='+name+']');
  await fn({app,open,wait,found,ready,escape,select,saved,get,visible,coords,anchor,mouse,point,begin,draw,action});
});

let original,perpetual;
await run(async({app,open,wait,found,ready,escape,select,saved,get,visible,coords,anchor,mouse,point,begin,draw,action})=>{
  await open(true);
  await app.click('#chart-focus');
  await wait("innerWidth>800 && document.querySelector('#chart-focus').textContent==='还原'",'专注');
  await begin();
  await point(await coords(.41,.55));await point(await coords(.65,.55));
  await wait("document.querySelector('#fib-message').textContent.includes('同价')",'同价重选');
  await escape();
  await wait("document.querySelector('#fib-message').hidden",'取消半成品');
  assert.equal(await app.evaluate("document.querySelector('#chart-focus').textContent"),'还原');
  assert.deepEqual(await saved(),{});
  await escape();await ready();

  await draw();
  const initial=await get(symbol,()=>true,'保存正向回撤');
  const verify=async line=>{
    const price=await app.evaluate("Number(document.querySelector('[data-fib] path[data-ratio=\"38.2\"]').dataset.price)");
    assert.ok(Math.abs(price-(line.end.price-(line.end.price-line.start.price)*.382))<1e-9);
  };
  await verify(initial);
  await app.click('#chart-fib');await action('reverse');
  const reverse=await get(symbol,line=>line.start.price===initial.end.price,'反向回撤');
  assert.deepEqual(reverse.end,initial.start);await verify(reverse);
  await action('toggle');assert.equal(await visible(),0);
  await action('toggle');assert.equal(await visible(),1);
  await action('ratios');
  await app.click('.fib-ratios input[value="23.6"]');await app.click('.fib-ratios button[type=submit]');
  await escape();
  const edited=await get(symbol,l=>!l.ratios.includes(23.6),'编辑比例');

  const destination=await coords(.57,.51);
  await mouse('mousePressed',await anchor());await mouse('mouseMoved',destination);
  await found('#fib-message:not([hidden])');await escape();await mouse('mouseReleased',destination);
  assert.deepEqual((await saved())[symbol][0],edited);
  await mouse('mousePressed',await anchor());await mouse('mouseMoved',destination);await mouse('mouseReleased',destination);
  original=await get(symbol,line=>line.start.time!==edited.start.time,'保存拖动锚点');
  assert.deepEqual(original.end,edited.end);

  const bars=()=>app.evaluate("document.querySelectorAll('#chart-plot [data-time]').length");
  const previous=await bars(),pivot=await coords(.43,.48);
  await app.command('Input.dispatchMouseEvent',{type:'mouseWheel',...pivot,deltaX:0,deltaY:-120});
  await until(async()=>await bars()<previous,'普通滚轮缩放');
  // Cover the full 800-candle buffer even after zooming in. The step changes
  // when price tags disappear on entering history, so use the full plot width.
  const width=await app.evaluate("document.querySelector('#chart-plot').clientWidth");
  const far={...pivot,x:pivot.x+Math.ceil(800*width/await bars())};
  await mouse('mousePressed',pivot);await mouse('mouseMoved',far);
  await mouse('mouseReleased',far);
  await wait("Number(document.querySelector('#chart-plot').dataset.buffer)>=1600",'平移触发分页');
  assert.equal(await visible(),0);
  await point(await coords(.45,.45),2);
  await wait("document.querySelector('#chart-back').hidden && !!document.querySelector('[data-fib]')",'双击返回最新');
  assert.deepEqual((await saved())[symbol][0],original);

  await select('interval','4h');
  await wait("document.querySelector('#chart-direction').textContent.includes('4 小时')",'切换周期');
  await found('[data-fib]');assert.deepEqual((await saved())[symbol][0],original);
  await select('interval','1h');
  await select('market','okxMark');
  await wait("document.querySelector('#chart-source').textContent.includes('标记价')",'切至标记价');
  assert.equal(await visible(),0);
  await draw();
  perpetual=await get(mark,()=>true,'保存独立标记价回撤');
  await select('market','okxLast');
  await wait("document.querySelector('#chart-source').textContent.includes('最新价')",'切至永续成交价');
  assert.equal(await visible(),0);
  await select('market','spot');await found('[data-fib]');
  assert.deepEqual((await saved())[symbol][0],original);
  await app.click('.chart-alerts [data-rule="1"]');
  await wait("innerWidth===340 && innerHeight===404",'原提醒可编辑');
  await escape();await ready();
  assert.equal((await app.invoke('list_rules',{symbol}))[0].target,'95');
  assert.deepEqual(await app.invoke('alert_history'),[]);
});

await run(async({app,open,found,saved,action})=>{
  await open();await found('[data-fib]');
  assert.deepEqual((await saved())[symbol][0],original);
  await app.click('#chart-fib');await action('delete');
  await until(async()=>!(await saved())[symbol],'删除当前市场画线');
  assert.deepEqual((await saved())[mark][0],perpetual);
});

await run(async({app,open,found,visible,select})=>{
  await open();await app.click('#chart-fib');await found('#fib-new');
  assert.equal(await visible(),0);
  await select('market','okxMark');await found('[data-fib]');
  assert.equal((await app.invoke('list_rules',{symbol})).length,1);
});

await writeFile(sidecar,'{');
await run(async({app,open,wait})=>{
  await open();await app.click('#chart-fib');
  await wait("document.querySelector('.fib-manager .chart-error')?.textContent.includes('保留原件')",'坏文件隔离');
  assert.equal(await app.evaluate("!!document.querySelector('#fib-new')"),false);
  assert.equal((await app.invoke('list_rules',{symbol})).length,1);
});
assert.equal(await readFile(sidecar,'utf8'),'{');
console.log('回撤双向、比例、拖动取消、视口与提醒交互、跨来源、重启、删除及坏文件隔离通过');
