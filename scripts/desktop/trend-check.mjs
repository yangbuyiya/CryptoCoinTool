import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withDesktop } from './session.mjs';

const helper = fileURLToPath(new URL('./windows.ps1', import.meta.url));
export function windows(mode, identity='', argument='') {
  const output = execFileSync('powershell.exe', ['-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass',
    '-File',helper,'-Mode',mode,...(identity?['-Identity',identity]:[]),...(argument?['-Argument',argument]:[])],
  {encoding:'utf8',windowsHide:true});
  return output.trim() ? JSON.parse(output) : null;
}
const HOUR = 3_600_000;
const pair = base => ({exchange:'binance', symbol:base+'USDT', base, quote:'USDT'});
const title = {stop:'做空止损',tp1:'做空第一止盈',tp2:'做空第二止盈'};
const levelRow = {stop:3,tp1:4,tp2:5};
const quote = (app, price, stale=false) => app.invoke('demo_quote',{symbol:'ETHUSDT',price:String(price),change:'-1.2',stale});
const rules = app => app.invoke('list_rules',{symbol:'ETHUSDT'});
const text = (app, selector) => app.evaluate('document.querySelector('+JSON.stringify(selector)+')?.innerText');
const shown = (app, selector) => app.evaluate('Boolean(document.querySelector('+JSON.stringify(selector)+'))');

async function draft(app, level) {
  const row = '#trend-content > .trend-plan > :nth-child('+levelRow[level]+')';
  const displayed = await until(()=>text(app, row+' strong'),'方案初始价');
  await app.click(row+' button');
  await until(async()=> (await text(app,'#editor-heading')) === '新增'+title[level]+'档位','方案编辑器');
  assert.equal(await text(app, '#editor-pair'), 'ETH / USDT');
  assert.equal(await text(app, '#editor-direction'), '触发方向 '+(level==='stop'?'≥':'≤'));
  assert.equal(await app.evaluate("document.querySelector('#rule-target').value"), displayed);
}
async function saveLevel(app, level, target) {
  await draft(app, level);
  await app.input('#rule-target',target);
  await app.click('#submit-rule');
  await until(() => shown(app,'#rule-dialog[data-active]'), '返回所选币种趋势');
  const rule=(await rules(app)).find(r=>r.origin?.level===level);
  assert.equal(rule.target,String(target));
  assert.equal(rule.origin.side,'short');
  assert.equal(rule.origin.interval,'1h');
  assert.equal(rule.comparison, level==='stop'?'atOrAbove':'atOrBelow');
}
async function checkMonitor(exe, identity, monitor) {
  const profile = await mkdtemp(join(tmpdir(),'tick-trend-desktop-'));
  const settings = join(profile,'settings.json');
  const snapshot = JSON.stringify({version:1,watchlist:['BTC','ETH','SOL'].map(pair),
    rules:[{id:5,pair:pair('BTC'),kind:'buy',target:'2.12345678',status:'paused'}],
    history:[{ruleId:5,pair:pair('BTC'),kind:'buy',target:'2.12345678',price:'2',timeMs:1000,recovered:false,delivery:'sent'}],
    nextRuleId:14,window:{position:monitor.position,size:monitor.scale===2?[280,140]:[312,180],opacity:100,alwaysOnTop:false}});
  await writeFile(settings,snapshot);
  const env = {CRYPTO_COIN_TOOL_DEMO:'1', CRYPTO_COIN_TOOL_TEST_CONFIG:settings};
  const saved = async () => JSON.parse(await readFile(settings,'utf8'));
  const evidence={scale:monitor.scale,profile};
  await withDesktop(exe, profile, {...env, CRYPTO_COIN_TOOL_ACCEPTANCE:'trend'}, async app => {
    const ready = await until(async()=> (await app.invoke('quote_snapshot')).find(r=>r.symbol==='ETHUSDT' && r.price==='100.00'), 'ETH 初始价 100');
    assert.equal(ready.stale,false);
    assert.equal(await app.evaluate('devicePixelRatio'),monitor.scale);
    const bounds = () => app.evaluate('[screenX,screenY,innerWidth,innerHeight]');
    const originalBounds = await bounds();
    await app.startCounts();
    assert.deepEqual(await app.counts(),{requests:0,calculations:0});
    await app.click('[data-symbol="ETHUSDT"] .quote-row');
    await until(()=>app.evaluate('innerWidth===420 && innerHeight===388'),'单币详情尺寸');
    assert.deepEqual(await app.counts(),{requests:0,calculations:0});
    const boundary = Math.floor(Date.now()/HOUR)*HOUR+HOUR;
    const beforeClose = Date.now();
    const margin=18000;
    await app.invoke('demo_trend_feed',{outage:false,clockMs:boundary-margin});
    await app.click('#trend-tab');
    await until(()=>shown(app,'#trend-content > .trend-plan button'),'做空主方案');
    assert.ok((await text(app,'#trend-content')).includes('做空主方案'));
    const initialStamp=await text(app,'.trend-time');
    assert.deepEqual(await app.counts(),{requests:1,calculations:1});
    // Cancel a prefill, then return from immediate-trigger confirmation without writing it.
    await draft(app,'tp1'); await app.input('#rule-target','101.00000001'); await app.click('#submit-rule');
    await until(async()=> (await text(app,'#submit-rule'))==='仍然保存并触发','已达标二次确认');
    await app.click('#cancel-rule'); assert.equal(await app.evaluate("document.querySelector('#rule-target').value"),'101.00000001');
    await app.click('#cancel-rule'); assert.equal((await rules(app)).length,0);
    for (const [level,target] of [['tp1',98],['tp2',95],['stop',104]]) await saveLevel(app,level,target);
    assert.equal(await readFile(join(profile,'settings.v1.bak'),'utf8'),snapshot);
    assert.equal((await saved()).version,3);
    await until(()=>app.evaluate('innerWidth===420 && innerHeight===388'),'编辑器关闭后恢复趋势详情');
    // Coverage snapshots reset their counters. Start the hidden interval at minimize.
    await app.counts();
    await app.invoke('demo_trend_feed',{outage:true});
    await app.invoke('control_window',{action:'minimize'});
    await until(async()=> (await app.invoke('demo_window_state'))[0], '原生窗口最小化');
    assert.ok(Date.now()-beforeClose<margin,'应在模拟收盘前最小化');
    await until(async()=> (await app.invoke('demo_window_state'))[1].includes('65,100.00'), '首项 BTC 更新');
    await delay(Math.max(1000,margin+900-(Date.now()-beforeClose)));
    assert.equal((await app.invoke('demo_window_state'))[0],true);
    await quote(app,95);
    const records=(await app.invoke('alert_history')).filter(r=>r.pair.base==='ETH');
    assert.equal(records.length,2);
    const notifications=await until(()=>{
      const list=windows('notifications',identity);
      return records.every(r=>list.some(n=>n.launch===identity+'://record/'+r.ruleId+'/'+r.timeMs)) && list;
    }, '两档原生通知均进入 Windows 通知历史',30000);
    for(const record of records){
      assert.equal(record.price,'95'); assert.equal(record.delivery,'sent');
      assert.equal(record.comparison,'atOrBelow');
      const uri=identity+'://record/'+record.ruleId+'/'+record.timeMs;
      const matching=notifications.filter(n=>n.launch===uri);
      assert.equal(matching.length,1);
      assert.ok(matching[0].title.includes(title[record.origin.level]+' ≤ '+Number(record.target).toFixed(2)));
      assert.ok(matching[0].body.includes('95.00 USDT')); assert.equal(matching[0].action,uri);
    }
    evidence.minimized=await app.counts(); assert.deepEqual(evidence.minimized,{requests:0,calculations:0});
    for(const record of records){
      const key=record.ruleId+'-'+record.timeMs;
      const uri=identity+'://record/'+record.ruleId+'/'+record.timeMs;
      windows('action',identity,uri);
      await until(()=>shown(app,'#history [aria-current="true"][data-record="'+key+'"]'), '通知动作定位对应记录 '+key);
      assert.ok((await text(app,'#history [aria-current="true"]')).includes(title[record.origin.level]));
      assert.equal((await app.invoke('demo_window_state'))[0],false);
    }
    evidence.notifications=records.map(r=>({level:r.origin.level,target:r.target,actual:r.price,record:r.ruleId+'-'+r.timeMs}));
    await app.click('#close-history');
    await until(async()=> (await text(app,'#trend-content')).includes('行情过期'), 'K 线断流保留旧结果');
    assert.equal(await text(app,'.trend-time'),initialStamp);
    await quote(app,104,true);
    assert.equal((await rules(app)).find(r=>r.kind==='stopLoss').status,'enabled');
    await app.invoke('demo_trend_feed',{outage:false});
    await app.click('#trend-content .trend-status button');
    await until(async()=> (await text(app,'.trend-time'))!==initialStamp && !await shown(app,'.trend-status'),'恢复并补齐新收盘');
    assert.equal((await rules(app)).find(r=>r.kind==='stopLoss').status,'enabled');
    await quote(app,104);
    assert.equal((await rules(app)).find(r=>r.kind==='stopLoss').status,'triggered');
    await app.stopCounts();
    // Historical origin survives editing and deleting a fired rule.
    await app.click('#rules-tab');
    await app.click('#new-rule');
    await app.input('#rule-target','1'); await app.click('#submit-rule');
    await until(async()=> (await rules(app)).length===4,'四档已保存');
    await app.click('#rule-dialog [data-close]'); await app.click('#open-search');
    const remove = async () => {
      await app.click('#managed-pairs [aria-label="移出 ETH"]');
      await until(async()=> (await text(app,'#remove-message')).includes('暂停 4 条'),'移出影响总数');
      const details=await text(app,'#remove-details');
      for(const part of ['1 条买入价','2 条止盈价','1 条止损价']) assert.ok(details.includes(part));
    };
    await remove(); await app.click('#cancel-remove');
    assert.equal((await rules(app)).filter(r=>r.status==='enabled').length,1);
    await remove(); await app.click('#confirm-remove');
    await until(async()=> (await app.invoke('list_watchlist')).length===2,'移出 ETH');
    assert.ok((await rules(app)).every(r=>r.status==='paused'));
    await app.input('#market-search','ETH'); await app.click('#search-results [aria-label="添加 ETH/USDT"]');
    await until(async()=> (await app.invoke('list_watchlist')).length===3,'重新加入 ETH');
    await app.click('#search-dialog [data-close]'); await app.click('[data-symbol="ETHUSDT"] .quote-row');
    assert.ok((await rules(app)).every(r=>r.status==='paused'));
    const fired=records[0];
    const row='#rules [data-id="'+fired.ruleId+'"]';
    await until(()=>shown(app,row+'[data-status="paused"]'),'重新加入后列表刷新');
    assert.ok((await text(app,row)).includes(title[fired.origin.level]));
    await app.click(row+' .tier-actions button'); await app.input('#rule-target',93); await app.click('#submit-rule');
    await until(async()=> (await rules(app)).find(r=>r.id===fired.ruleId).target==='93','编辑已触发档');
    await app.click(row+' .tier-actions button:last-child');
    const historical=(await app.invoke('alert_history')).find(r=>r.ruleId===fired.ruleId);
    assert.equal(historical.target,fired.target); assert.deepEqual(historical.origin,fired.origin);
    await app.click('#rules-history');
    await until(()=>shown(app,'#history-dialog[data-active][open]'),'从提醒列表进入历史');
    assert.ok((await text(app,'#history')).includes(title[fired.origin.level]+' ≤ '+fired.target));
    await app.click('#close-history');
    await app.click('#rule-dialog [data-close]');
    await until(async () => (await bounds()).every((value,i) => value === originalBounds[i]),'恢复小窗位置与尺寸');
    evidence.restoredBounds = originalBounds;
  });
  const beforeRestart = await saved();
  await withDesktop(exe, profile, env, async app=>{
    assert.deepEqual(await app.invoke('list_watchlist'),beforeRestart.watchlist);
    assert.deepEqual(await rules(app),beforeRestart.rules.filter(r=>r.pair.base==='ETH'));
    assert.deepEqual((await app.invoke('alert_history')).reverse(),beforeRestart.history);
    assert.equal((await app.invoke('list_rules',{symbol:'BTCUSDT'}))[0].status,'paused');
    await quote(app,1);
    await app.click('[data-symbol="ETHUSDT"] .quote-row');
    const manual=(await rules(app)).find(r=>r.kind==='buy');
    await app.click('#rules [data-id="'+manual.id+'"] .tier-actions button:nth-child(2)');
    await until(async()=> (await text(app,'#submit-rule'))==='仍然保存并触发','重新启用前预检');
    await app.click('#submit-rule');
    await until(async()=> (await rules(app)).find(r=>r.id===manual.id).status==='triggered','手动启用后触发一次');
    assert.ok((await rules(app)).filter(r=>r.id!==manual.id).every(r=>r.status==='paused'));
  });
  const afterExit=await readFile(settings,'utf8'); await delay(1100);
  assert.equal(await readFile(settings,'utf8'),afterExit);
  console.log(JSON.stringify(evidence));
}
export async function checkTrends(executable, identity='com.cryptocointool.trendcheck') {
  const monitors=windows('monitors');
  for(const scale of [1,2]){
    const monitor=monitors.find(m=>m.scale===scale);
    assert.ok(monitor,'缺少 '+scale*100+'% 的 Windows 显示器');
    await checkMonitor(executable,identity,monitor);
  }
}
