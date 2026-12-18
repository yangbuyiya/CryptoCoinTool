// Windows WebView2 offline smoke test. Build with a separate identifier if TICK is running.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withDesktop } from './session.mjs';

assert.equal(process.platform, 'win32');
const exe = resolve(process.argv[2] ?? 'src-tauri/target/debug/crypto-coin-tool.exe');
const profile = await mkdtemp(join(tmpdir(), 'tick-account-'));
const settings = join(profile, 'settings.json');
const env = {
  CRYPTO_COIN_TOOL_TEST_CONFIG: settings,
  CRYPTO_COIN_TOOL_DEMO: '1',
  CRYPTO_COIN_TOOL_DEMO_ACCOUNT: '1',
  CRYPTO_COIN_TOOL_FAIL_NOTIFICATION: '1',
  CRYPTO_COIN_TOOL_ACCEPTANCE: 'visual',
  CRYPTO_COIN_TOOL_TRACE_PREVIEW: '1',
};
const spot = { exchange: 'binance', base: 'BTC', quote: 'USDT', symbol: 'BTCUSDT' };
const other = { ...spot, exchange: 'okx', symbol: 'BTC-USDT' };
const samples = ['fake-key-71343', 'fake-secret-81553', 'fake-pass-73446'];
const markers = [...samples, '12.31415', '90071992547410033', '68345.6', '3021.6', '62345.6', 'ETH-USD-270326'];
function clean(value) {
  for (const marker of markers) assert.ok(!JSON.stringify(value).includes(marker), 'private value on public surface');
}
async function shot(command, name) {
  if (!process.env.TICK_ACCOUNT_SHOTS) return;
  await delay(150);
  const { data } = await command('Page.captureScreenshot');
  await writeFile(join(process.env.TICK_ACCOUNT_SHOTS, name + '.png'), Buffer.from(data, 'base64'));
}

// WebView2 screenshots bypass OS capture rules. Inspect only the spawned
// widget's native HWND and request a fresh taskbar preview independently.
async function checkCapture(pid, enabled, preview = true) {
  const trace = join(profile,'taskbar-preview.json');
  if (preview) await rm(trace, {force:true});
  const result = execFileSync('powershell.exe', ['-NoProfile','-NonInteractive','-File',resolve('scripts/desktop/windows.ps1'),
    '-Mode',preview ? 'accountPreview' : 'accountAffinity','-Identity',exe,'-Argument',String(pid)],
    {windowsHide:true, encoding:'utf8'});
  // WDA_EXCLUDEFROMCAPTURE / WDA_NONE
  assert.equal(JSON.parse(result), enabled ? 0x11 : 0, 'Windows 窗口截图保护状态');
  if (preview) {
    const data = JSON.parse(await readFile(trace,'utf8'));
    assert.ok(data.neutral && data.first === null && data.count === 0);
    clean(data);
  }
}

async function check({ pid, invoke, evaluate, click, input, command }) {
  const wait = (expr, label) => until(() => evaluate(expr), label);
  const demo = action => invoke('demo_account', { action });
  const text = id => evaluate('document.getElementById(' + JSON.stringify(id) + ').innerText');
  const positions = () => wait("document.querySelectorAll('#account-list details').length===2", '双仓');
  const live = () => wait("document.querySelector('#account-stream').dataset.state==='live'", '账户推送已校准');
  const btc = '#watchlist [data-symbol="BTC-USDT"] .quote-positions';
  const hedged = () => wait(`document.querySelectorAll('${btc} [data-direction]').length===2`, '同币种双向持仓');
  const summary = () => wait("document.querySelector('#summary-open').innerText.includes('USDT')", '常驻持仓');
  const size = (w,h) => wait(`Math.abs(innerWidth-${w})<=1 && Math.abs(innerHeight-${h})<=1`, '小窗尺寸');
  async function openSettings() {
    await click('#open-settings');
    // 等待原生窗口从紧凑模式扩到设置页尺寸，再按坐标点击菜单。
    await size(320,290);
    await wait("!!document.querySelector('#settings-dialog[data-active] #settings-home:not([hidden])')", '设置菜单');
  }
  const closeSettings = () => click('#settings-dialog [data-close]');
  const form = () => wait("!!document.querySelector('#account-form:not([hidden])')", '未连接引导');
  const state = () => invoke('account_status');
  const close = () => click('#account-close');
  // 按委托动作定位，防止将另一笔委托的止盈止损误当成本行条件。
  async function checkPlans(action, expected, screenshot) {
    const actions = await evaluate("[...document.querySelectorAll('#account-list .account-side')].map(node => node.innerText)");
    assert.ok(actions.includes(action), `未找到${action}，现有委托为 ${actions.join('、')}`);
    const row = `#account-list details:nth-child(${actions.indexOf(action) + 1})`;
    await click(row + ' summary');
    await evaluate(`document.querySelector('${row}').scrollIntoView({block:'nearest'})`);
    const plans = await evaluate(`[...document.querySelectorAll('${row}[open] .account-plans dd')].map(node => node.innerText)`);
    assert.deepEqual(plans, expected, action);
    const details = await evaluate(`document.querySelector('${row}').innerText`);
    if (screenshot) await shot(command, screenshot);
    await click(row + ' summary');
    return details;
  }
  assert.equal(await demo('count'), 0);
  await evaluate(`(async () => {
    window.publicEvents = [];
    for (const topic of ['quotes','alerts-changed','chart-kline']) {
      await window.__TAURI__.event.listen(topic, event => window.publicEvents.push([topic,event.payload]));
    }
  })()`);
  assert.equal((await invoke('display_prefs')).showPositionSummary, false);
  assert.equal((await invoke('display_prefs')).screenshotProtection, false);
  assert.equal((await state()).remembered, false);
  await assert.rejects(invoke('account_fetch', {page:'arbitrary'}));
  await assert.rejects(invoke('account_fetch', {page:'positions'}));
  await size(312,180);
  await click('#open-account');
  await form();
  await size(540,448);
  await shot(command, 'connect');
  assert.equal(await evaluate("document.querySelectorAll('#account-form [type=password]').length"), 3);
  assert.equal(await evaluate("document.querySelector('#account-remember').checked"), false);
  await input('#account-api-key', samples[0]);
  await demo('toggle');
  await demo('toggle');
  await wait("!document.querySelector('#account-dialog').open && !document.querySelector('#account-api-key').value", '快速老板键清空输入');
  await size(312,180);
  await openSettings();
  await click('#menu-general');
  await click('#settings-account');
  await form();
  for (const [i,id] of ['api-key','secret-key','passphrase'].entries()) await input('#account-' + id, samples[i]);
  await click('#account-connect');
  await positions();
  assert.ok(await evaluate("[...document.querySelectorAll('#account-form input')].every(x=>x.type!=='password'||!x.value)"));
  assert.equal(await text('account-status'), '已连接 · 只读');
  clean(await state());
  assert.equal((await state()).remembered, false);
  await click('#account-list summary');
  await live();
  await wait("document.querySelector('#account-list details[open]').innerText.includes('按标记价估算')", '标记价盈亏');
  const first = await evaluate("document.querySelector('#account-list .account-upl').innerText");
  const count = await demo('count');
  await until(async () => (await evaluate("document.querySelector('#account-list .account-upl').innerText"))!==first,'实时盈亏',2000);
  assert.equal(await demo('count'), count);
  assert.ok(await evaluate("document.activeElement===document.querySelector('#account-list details[open] summary')"));
  await shot(command, 'positions');
  await checkCapture(pid, false);
  assert.match(await text('account-list'), /预估强平价/);
  await click('[data-account-page="orders"]');
  await wait("document.querySelector('#account-list').innerText.includes('部分成交')", '普通委托');
  const ordinary = await checkPlans('买入开多', ['多仓止损 · 标记价 ≤ 61234.56 · 市价'], 'orders');
  assert.match(ordinary, /剩余张数\s*6 张/);
  await live();
  await demo('fill');
  await wait("document.querySelector('#account-list').childElementCount===0 && document.querySelector('#account-notice').innerText.includes('暂无')", '成交后移除普通委托');
  await click('[data-account-page="algos"]');
  await wait("document.querySelector('#account-list').innerText.includes('双向止盈止损')", '策略委托');
  await checkPlans('卖出平多', [
    '多仓止盈 · 最新价 ≥ 68345.6 · 市价',
    '多仓止损 · 标记价 ≤ 63124.5 · 市价',
  ], 'algo');
  const net = await checkPlans('买入平空', [
    '空仓止盈 · 指数价 ≤ 3021.6 · 委托价 3020',
    '空仓止损 · 标记价 ≥ 3512.8 · 市价',
  ]);
  assert.match(net, /净持仓 · 7 张 · 只减仓/);
  await checkPlans('卖出开空', [
    '计划委托 · 指数价 64758.3 · 市价',
    '附带 · 空仓止盈 · 最新价 ≤ 62345.6 · 市价',
    '附带 · 空仓止损 · 标记价 ≥ 66891.3 · 市价',
  ], 'algo-short');
  await live();
  await demo('dropWs');
  await wait("document.querySelector('#account-stream').dataset.state==='fallback'", '断流切换快照');
  await demo('online');
  await live();
  await demo('offline');
  await click('#account-refresh');
  await wait("document.querySelector('#account-fresh').innerText.includes('非最新')", '失败保留原时间');
  assert.doesNotMatch(await text('account-error'), /raw response/);
  await demo('online');
  await click('#account-refresh');
  await wait("document.querySelector('#account-fresh').innerText.includes('更新于')", '重新获取完整快照');
  await close();
  await wait("document.activeElement.id==='settings-account'", '恢复设置焦点');
  await size(320,290);
  await closeSettings();
  await size(312,180);
  assert.equal(await evaluate("document.querySelector('#account-summary').hidden"), true);
  await openSettings();
  await click('#menu-display');
  assert.equal(await evaluate("document.querySelector('#screenshot-protection').checked"), false);
  await click('#show-position-summary');
  await click('#show-change');
  await click('#screenshot-protection');
  await until(async () => {
    const prefs = await invoke('display_prefs');
    return prefs.showPositionSummary && !prefs.showChange && prefs.screenshotProtection;
  }, '三个独立的显示开关');
  await shot(command, 'screenshot-settings');
  await closeSettings();
  await summary();
  await checkCapture(pid, true);
  await shot(command, 'empty');
  await click('#summary-next');
  assert.match(await text('summary-open'), /ETH-USD-270326/);
  await click('#summary-open');
  await positions();
  await checkCapture(pid, true);
  assert.match(await evaluate("document.querySelector('#account-list details[open]').innerText"), /ETH-USD-270326/);
  await close();
  await wait("document.querySelector('#summary-index').textContent==='2/2'", '恢复摘要选择');
  await click('#summary-prev');
  await summary();
  await click('#add-first');
  for (const symbol of [spot.symbol, other.symbol, 'ETHUSDT', 'SOLUSDT']) {
    await evaluate(`(() => {
      const select = document.querySelector('#market-exchange');
      select.value = '${symbol.includes('-') ? 'okx' : 'binance'}';
      select.dispatchEvent(new Event('change', {bubbles:true}));
    })()`);
    await input('#market-search', symbol.slice(0,3));
    await click(`#search-results [data-symbol="${symbol}"] button:enabled`);
    await wait(`!!document.querySelector('#watchlist [data-symbol="${symbol}"]')`, symbol);
  }
  await click('#search-dialog [data-close]');
  await invoke('demo_quote', {symbol:spot.symbol, price:'65123.45', change:'1', stale:false});
  await invoke('market_source', {exchange:'okx'});
  await invoke('demo_quote', {symbol:other.symbol, price:'64980', change:'-1', stale:false});
  await wait("document.querySelectorAll('#watchlist li').length===4", '双交易所');
  await until(async () => (await invoke('demo_window_state'))[1].includes('BTC'), '任务栏首项');
  await summary();
  await wait("document.querySelector('#watchlist').innerText.includes('65,123.45')", '币安报价');
  await shot(command, 'default');
  await demo('hedge');
  await hedged();
  assert.deepEqual(await evaluate(`[...document.querySelectorAll('${btc} [data-direction]')].map(el=>el.dataset.direction)`), ['long','short']);
  assert.ok(await evaluate(`document.querySelector('${btc}').title.includes('USDT') && !document.querySelector('[data-symbol="BTCUSDT"] .quote-positions')`));
  await openSettings();
  await click('#menu-display');
  await checkCapture(pid, false, false);
  await click('#screenshot-protection');
  await click('#show-change');
  await until(async () => {
    const prefs = await invoke('display_prefs');
    return prefs.showChange && prefs.showPositionSummary && !prefs.screenshotProtection;
  }, '关闭防截图且保留首页持仓');
  await closeSettings();
  await hedged();
  await checkCapture(pid, false);
  await shot(command, 'home-312');
  await openSettings();
  await click('#menu-general');
  await click('[data-width="280"]');
  await closeSettings();
  await size(280,140);
  await summary();
  await hedged();
  await evaluate("document.querySelector('#watchlist [data-symbol=\"BTC-USDT\"]').scrollIntoView({block:'start'})");
  await shot(command, 'compact');
  assert.ok(await evaluate(`(() => {
    const el = document.querySelector('${btc}');
    const left = el.previousElementSibling.getBoundingClientRect().right;
    const right = el.nextElementSibling.getBoundingClientRect().left;
    const [a,b] = [...el.children].map(x=>x.getBoundingClientRect());
    return left<=a.left && a.right<=right && a.bottom<=b.top &&
      [el,...el.children,el.nextElementSibling].every(x=>x.scrollWidth<=x.clientWidth+1);
  })()`), '多空持仓与现货价格互不遮挡');
  await demo('closeShort');
  await wait(`!!document.querySelector('${btc} [data-direction="long"]') && !document.querySelector('${btc} [data-direction="short"]')`, '平空后多头保留');
  await demo('offline');
  await wait("document.querySelector('#account-summary').dataset.state==='stale' && !document.querySelector('.quote-positions')", '失效隐藏全部行内金额');
  await demo('online');
  await summary();
  const edit = { type:'add', symbol:other.symbol, kind:'buy', target:'64000' };
  assert.equal((await invoke('edit_rule', {edit})).status, 'saved');
  await invoke('demo_quote', {symbol:other.symbol, price:'63998', change:'-1', stale:false});
  const history = await invoke('alert_history');
  assert.deepEqual(history.map(item => item.pair), [other]);
  assert.equal(history[0].delivery,'failed');
  clean(history);
  await wait("window.publicEvents.some(event=>event[0]==='alerts-changed')", '公开提醒事件');
  clean(await evaluate('window.publicEvents'));
  assert.ok(await evaluate(`(() => {
    const box = id => document.querySelector(id).getBoundingClientRect();
    const scroll = document.querySelector('#quote-scroll');
    return box('#open-account').right <= innerWidth && box('#summary-switch').right <= innerWidth &&
      box('#account-summary').bottom <= box('#quote-scroll').top && scroll.scrollHeight > scroll.clientHeight;
  })()`));
  await invoke('control_window', { action:'minimize' });
  await until(async () => (await invoke('demo_window_state'))[0], '最小化');
  await delay(400);
  await invoke('demo_chart_state', {restore:true});
  await summary();
  for (const mode of ['subtle','strip','trace']) {
    await invoke('set_presentation', {presentation:mode});
    await wait(`document.documentElement.dataset.presentation==='${mode}' && document.querySelector('#account-summary').hidden`, mode);
    clean(await evaluate('document.body.innerText'));
    assert.equal(await evaluate("document.querySelectorAll('.quote-positions,#watchlist [aria-description]').length"), 0);
  }
  const start = await demo('count');
  await delay(5200);
  assert.equal(await demo('count'), start);
  await invoke('set_presentation', {presentation:'default'});
  await summary();
  await click('#open-account');
  await positions();
  await click('[data-account-page="algos"]');
  await demo('toggle');
  await demo('toggle');
  await summary();
  assert.equal(await evaluate("document.querySelector('#account-list').childElementCount"), 0);
  for (const name of ['demo_window_state','quote_snapshot','alert_history','list_watchlist','display_prefs']) clean(await invoke(name));
  assert.deepEqual((await invoke('list_watchlist')).slice(0,2),[spot,other]);
  assert.equal(await invoke('market_source'), 'okx');
  assert.equal((await state()).connected, true);
  clean(await evaluate('JSON.stringify([localStorage,sessionStorage])'));
  await openSettings();
  await click('#menu-display');
  await click('#screenshot-protection');
  await until(async () => (await invoke('display_prefs')).screenshotProtection, '重新启用防截图');
  await until(() => evaluate("!document.querySelector('#show-chart-account').disabled"), '图表偏好可用');
  assert.equal((await invoke('account_chart_preferences')).enabled,false);
  await click('#show-position-summary');
  await click('#show-chart-account');
  await click('#chart-account-liquidation');
  await until(async () => {
    const chart = await invoke('account_chart_preferences');
    const prefs = await invoke('display_prefs');
    return !prefs.showPositionSummary && prefs.screenshotProtection && chart.enabled && !chart.liquidation;
  }, '图表账户独立开关不联动摘要和防截图');
  await closeSettings();
  await size(280,140);
  await demo('chartOrder');
  await demo('hedge');
  const beforeChart = await demo('count');
  await click('[data-symbol="BTC-USDT"] .quote-row');
  await click('#chart-tab');
  const market = async source => {
    await evaluate(`(() => {
      const menu = document.querySelector('#chart-market');
      menu.value = '${source}';
      menu.dispatchEvent(new Event('change'));
    })()`);
    await wait("!!document.querySelector('#chart-plot [data-time]')", '可用公开看板');
  };
  const cleared = () => wait(`document.querySelector('#chart-account-slot').hidden &&
    !document.querySelector('.account-chart-positions').childElementCount &&
    !document.querySelector('.account-chart-layer').childElementCount &&
    !document.querySelector('.account-chart-list').childElementCount`, '离开图表立即清空私有内容');
  const ready = () => wait(`!!document.querySelector('.account-chart-button:enabled') &&
    !document.querySelector('.account-chart-note').textContent`, '账户各分类完成校准');
  await wait("!!document.querySelector('#chart-plot [data-time]')",'现货 K 线');
  await cleared();
  assert.equal(await demo('count'),beforeChart);
  await demo('failProtection');
  await market('okxMark');
  await wait("document.querySelector('.account-chart-note').textContent.includes('防截图')",'防截图失败提示');
  assert.equal(await demo('count'),beforeChart);
  assert.equal(await evaluate("document.querySelector('.account-chart-layer').childElementCount"),0);
  await demo('restoreProtection');
  await market('okxLast');
  await ready();
  await checkCapture(pid,true);
  await wait("!!document.querySelector('.account-chart-layer button')",'当前挂单价签');
  await click('.account-chart-button');
  const rows = () => evaluate("document.querySelector('.account-chart-list').innerText");
  const detail = await rows();
  for (const fragment of ['多仓','空仓','USDT','剩余 6 张','指数价 64758.3','标记价 ≤ 63124.5','最新价 ≥ 68345.6','市价']) {
    assert.ok(detail.includes(fragment),fragment);
  }
  assert.doesNotMatch(detail,/预估强平|270326/);
  await shot(command,'chart-account');
  await demo('fill');
  await demo('closeShort');
  await until(async () => {
    const updated = await rows();
    return updated.includes('均价 65100') && !updated.includes('剩余 6 张') && !updated.includes('均价 65550');
  },'平仓和成交后只移除对应价签');
  await click('.account-chart-card button');
  const pan = (type,x) => command('Input.dispatchMouseEvent',
    {type,x,y:228,button:'left',buttons:type==='mouseReleased'?0:1,clickCount:1});
  await pan('mousePressed',110); await pan('mouseMoved',360); await pan('mouseReleased',360);
  await wait("!document.querySelector('#chart-back').hidden",'历史回看');
  await cleared();
  await click('#chart-reset');
  await ready();
  await click('#chart-minimize');
  await until(async () => (await invoke('demo_window_state'))[0],'图表最小化');
  await cleared();
  await invoke('demo_chart_state',{restore:true});
  await ready();
  await demo('toggle');
  await cleared();
  await demo('toggle');
  await ready();
  clean(await evaluate('window.publicEvents'));
  clean(await evaluate('JSON.stringify([localStorage,sessionStorage])'));
  clean(await readFile(join(profile,'okx-account','chart-layers.json'),'utf8'));
  for (const cmd of ['demo_window_state','quote_snapshot','alert_history','list_watchlist','display_prefs']) clean(await invoke(cmd));
  await market('spot');
  await cleared();
  await click('#rule-dialog [data-close]');
  await size(280,140);
  await openSettings();
  await click('#menu-display');
  await click('#show-position-summary');
  await closeSettings();
  await summary();
}

// Optional, with a real, randomly named Windows credential containing only synthetic
// values. Exercise the actual "remember" checkbox and restart, then always remove it.
async function checkRemembered() {
  const record = join(profile, 'okx-account', 'okx-vault.json');
  try {
    await withDesktop(exe,profile,env,async ({invoke,click,input,evaluate}) => {
      assert.equal(await invoke('demo_account',{action:'count'}),0);
      await click('#summary-open');
      await until(() => evaluate("!document.querySelector('#account-form').hidden"), '配置凭据');
      for (const [i,id] of ['api-key','secret-key','passphrase'].entries()) await input('#account-' + id, samples[i]);
      await click('#account-remember');
      await click('#account-connect');
      await until(async () => (await invoke('account_status')).remembered, '系统凭据库写入');
      const saved = JSON.parse(await readFile(record,'utf8'));
      assert.deepEqual(Object.keys(saved).sort(),['enabled','id']);
      clean(saved);
      await click('#account-close');
      await click('#open-settings');
      await click('#menu-display');
      await click('#show-position-summary');
      await until(async () => !(await invoke('display_prefs')).showPositionSummary,'关闭摘要');
    });
    await withDesktop(exe,profile,env,async ({invoke,click,evaluate}) => {
      const status = await invoke('account_status');
      assert.ok(status.remembered && !status.connected);
      assert.equal(await invoke('demo_account',{action:'count'}),0);
      await click('#open-account');
      await until(() => evaluate("document.querySelectorAll('#account-list details').length===2"),'记住的凭据重新验权');
      assert.ok(await invoke('demo_account',{action:'count'}) >= 3);
      await click('#account-manage');
      await click('#account-disconnect');
      await until(async () => !(await invoke('account_status')).remembered,'忘记系统凭据');
    });
  } finally {
    if (await readFile(record).then(() => true, e => { if (e.code === 'ENOENT') return false; throw e; })) {
      await withDesktop(exe,profile,env,async ({invoke}) => {
        await invoke('demo_account',{action:'count'});
        await invoke('account_disconnect');
      });
    }
  }
  await assert.rejects(readFile(record),{code:'ENOENT'});
  console.log('Windows 系统凭据库记住、按需恢复、断开及移除通过');
}

try {
  await writeFile(settings, JSON.stringify({
    version:3, watchlist:[], rules:[], history:[], nextRuleId:1, window:{size:[312,180],position:[100,100],alwaysOnTop:false},
  }));
  await withDesktop(exe,profile,env,check);
  await withDesktop(exe,profile,env,async ({pid,invoke,click,evaluate}) => {
    assert.equal((await invoke('account_status')).connected, false);
    assert.equal((await invoke('display_prefs')).showPositionSummary,true);
    assert.equal((await invoke('display_prefs')).showChange,true);
    assert.equal((await invoke('display_prefs')).screenshotProtection,true);
    assert.equal((await invoke('account_chart_preferences')).enabled,true);
    assert.equal((await invoke('account_chart_preferences')).liquidation,false);
    assert.equal(await invoke('market_source'),'okx');
    await until(() => evaluate("document.querySelector('#summary-open').innerText.includes('连接 OKX')"),'重启未记住');
    assert.equal(await invoke('demo_account',{action:'count'}),0);
    await click('#summary-open');
    await until(() => evaluate("!document.querySelector('#account-form').hidden"), '再次连接');
    await invoke('account_connect',{credentials:{site:'global',apiKey:samples[0],secretKey:samples[1],passphrase:samples[2]},remember:false});
    await click('#account-close');
    await until(() => evaluate("document.querySelector('#summary-open').innerText.includes('USDT')"),'重新获取摘要');
    await checkCapture(pid, true);
    await click('#open-account');
    await click('#account-manage');
    await click('#account-disconnect');
    await until(async () => !(await invoke('account_status')).connected,'确认断开');
    await click('#account-close');
    await until(() => evaluate("document.querySelector('#summary-open').innerText.includes('连接 OKX')"), '断开后摘要无旧数据');
    clean(await evaluate("document.body.innerText"));
  });
  if (process.argv.includes('--native-vault')) await checkRemembered();
  for (const file of await readdir(profile, {withFileTypes:true})) {
    if (file.isFile()) clean(await readFile(join(profile, file.name),'utf8'));
  }
  console.log('OKX 持仓实时盈亏、图表账户图层、首页多空、开平仓止盈止损、委托成交、断线恢复、快速隐藏、防截图开关、任务栏隐私与重启隔离通过');
} finally {
  await rm(profile,{recursive:true,force:true,maxRetries:5});
}
