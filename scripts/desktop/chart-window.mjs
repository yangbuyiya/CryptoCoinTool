import assert from 'node:assert/strict';
import {mkdtemp,readFile,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {withDesktop,until} from './session.mjs';
import {windows} from './trend-check.mjs';

const exe = resolve(process.argv[2] || 'src-tauri/target/debug/tick-chart-qa.exe');
const monitors = windows('monitors');
const bounds = app => app.evaluate('[screenX,screenY,innerWidth,innerHeight,devicePixelRatio]');
const expectSize = (app,w,h) => until(()=>app.evaluate('innerWidth==='+w+' && innerHeight==='+h),w+'×'+h);
for (const [width,height,scale] of [[312,180,1],[280,140,2],[376,216,1]]) {
  const monitor = monitors.find(m=>m.scale===scale);
  assert.ok(monitor, '缺少缩放 '+scale+' 的显示器');
  const profile = await mkdtemp(join(tmpdir(),'tick-chart-window-'));
  const settings = join(profile,'settings.json');
  const [,,right,bottom] = monitor.area;
  const position = [right-width*scale-48,bottom-height*scale-48];
  const config = {version:2,watchlist:['BTC','ETH','SOL'].map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
    rules:[],history:[],nextRuleId:1,window:{size:[width,height],position,opacity:72,alwaysOnTop:true}};
  await writeFile(settings,JSON.stringify(config));
  const env = {CRYPTO_COIN_TOOL_DEMO:'1',CRYPTO_COIN_TOOL_TEST_CONFIG:settings};
  let home;
  await withDesktop(exe,profile,env,async app=>{
    await expectSize(app,width,height);
    home = await bounds(app);
    assert.equal(home.at(-1),scale);
    await app.click('[data-symbol=ETHUSDT] .quote-row');
    await expectSize(app,420,388);
    assert.equal(await app.evaluate("document.querySelector('#rules-tab').ariaPressed"),'true');
    await app.click('#chart-tab');
    await expectSize(app,800,560);
    assert.equal(await app.evaluate("document.querySelector('#rule-heading').textContent"),'ETH / USDT');
    assert.equal(await app.evaluate("getComputedStyle(document.querySelector('#rule-dialog'),'::before').opacity"),'0.72');
    assert.equal(windows('chartSize','',String(app.pid)),true);
    console.log('缩放后',await bounds(app));
    await expectSize(app,640,460);
    const escape=async()=>{
      for(const type of ['keyDown','keyUp'])await app.command('Input.dispatchKeyEvent',{type,key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
    };
    const maximized=()=>until(()=>app.evaluate('innerWidth>640 && innerHeight>460'),'专注最大化');
    await until(()=>app.evaluate("!!document.querySelector('[data-level=stop]:enabled')"),'方案就绪');
    await app.click('#chart-focus');await maximized();console.log('专注',await bounds(app));
    await app.click('#chart-layers summary');await escape();
    await until(()=>app.evaluate("!document.querySelector('#chart-layers').open"),'先关图层');
    await maximized();
    await app.click('[data-level=stop]');
    await expectSize(app,340,404).catch(async e=>{console.log('编辑器',await bounds(app));throw e;});
    await escape();await maximized();
    await app.click('#chart-out');
    await escape();await expectSize(app,640,460);
    await escape();await expectSize(app,width,height);
    assert.deepEqual(await bounds(app),home);
    await app.click('[data-symbol=ETHUSDT] .quote-row');
    await app.click('#chart-tab');await expectSize(app,640,460);
    await app.click('#trend-tab');
    await expectSize(app,420,388);
    await app.click('#rule-dialog [data-close]');
    await expectSize(app,width,height);
    assert.deepEqual(await bounds(app),home);
    await app.click('[data-symbol=ETHUSDT] .quote-row');
    await app.click('#chart-tab');
    await expectSize(app,640,460);
    await app.click('#chart-focus');await maximized();
  });
  const saved = JSON.parse(await readFile(settings,'utf8')).window;
  assert.deepEqual(saved.size,[width,height]);
  assert.deepEqual(saved.position,position);
  assert.equal(saved.alwaysOnTop,true);
  assert.equal(saved.opacity,72);
  await withDesktop(exe,profile,env,async app=>{
    await expectSize(app,width,height);
    assert.deepEqual(await bounds(app),home);
  });
  console.log({home,position,restored:true});
  if(scale===2){
    // Supply the saved physical coordinates of a monitor outside today's topology.
    config.window.position=[90000,90000];
    await writeFile(settings,JSON.stringify(config));
    await withDesktop(exe,profile,env,async app=>{
      await expectSize(app,width,height);
      const inside=()=>app.evaluate('screenX>=screen.availLeft && screenY>=screen.availTop && screenX+innerWidth<=screen.availLeft+screen.availWidth && screenY+innerHeight<=screen.availTop+screen.availHeight');
      assert.equal(await inside(),true);
      const restored=await bounds(app);
      await app.click('[data-symbol=ETHUSDT] .quote-row');
      await expectSize(app,420,388);
      await app.click('#chart-tab');await expectSize(app,800,560);
      assert.equal(await inside(),true);
      await app.click('#rule-dialog [data-close]');await expectSize(app,width,height);
      assert.deepEqual(await bounds(app),restored);
      console.log({missingMonitor:restored});
    });
  }
}
