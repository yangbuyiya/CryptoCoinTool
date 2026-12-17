import assert from 'node:assert/strict';
import test from 'node:test';
import { readFile } from 'node:fs/promises';
import vm from 'node:vm';
import { compactPnl, displayPnl, displayRatio } from '../../ui/account-rows.mjs';
import { positionLines } from '../../ui/account-quotes.mjs';
import { accountTarget, createAccountFeed, pnl, selectPosition, signed, tone } from '../../ui/account-controller.mjs';

function setup() {
  let now = 0;
  const timers = new Map();
  const clock = {
    setTimeout(fn, delay) { const id = Symbol(); timers.set(id, { fn, at: now + delay }); return id; },
    clearTimeout(id) { timers.delete(id); },
    advance(ms) {
      now += ms;
      for (const [id, { fn, at }] of timers) {
        if (at <= now) { timers.delete(id); fn(); }
      }
    },
  };
  const streams = [];
  const closed = [];
  const changes = [];
  let requests = 0;
  const feed = createAccountFeed({
    subscribe: (name, send) => { streams.push({ name, send }); },
    requestRefresh: () => { requests++; },
    onClosed: message => closed.push(message),
    render: state => changes.push({ ...state }),
    now: () => now,
    clock,
  });
  return { clock, streams, closed, feed, requests: () => requests, latest: () => changes.at(-1) };
}

test('进入即订阅，先显示初始快照，秒内连续推送盈亏，手动刷新等新列表且不重入', async () => {
  const { clock, streams, feed, requests, latest } = setup();
  await feed.start('summary');
  const [{ name, send }] = streams;
  assert.equal(name, 'summary');
  assert.equal(latest().busy, true);
  await feed.refresh();
  assert.equal(requests(), 0);
  send({ state: 'connecting', rows: [{ key: 'x', upl: '1' }] });
  assert.equal(latest().busy, false);
  assert.equal(latest().state, 'connecting');
  for (const upl of ['1.01', '1.02', '-0.002']) {
    clock.advance(100);
    send({ state: 'live', rows: [{ key: 'x', upl }], estimated: true });
    assert.equal(latest().rows[0].upl, upl);
    assert.equal(latest().estimated, true);
  }
  clock.advance(7000);
  assert.equal(requests(), 0);
  await feed.refresh();
  send({ state: 'live' });
  await feed.refresh();
  assert.equal(latest().busy, true);
  assert.equal(requests(), 1);
  assert.equal(latest().stamp, 300);
  send({ state: 'live', rows: [] });
  assert.deepEqual(latest().rows, []);
  assert.equal(latest().busy, false);
  assert.equal(latest().estimated, false);
  assert.equal(latest().stamp, 7300);
});

test('心跳保活不伪造更新时间，超时后的心跳仅触发一次校准，收到列表才恢复', async () => {
  const { clock, streams, feed, requests, latest } = setup();
  await feed.start('positions');
  const [{ send }] = streams;
  const rows = [{ key: 'x' }];
  send({ state: 'live', rows });
  for (let i = 0; i < 3; i++) {
    clock.advance(8000);
    send({ state: 'live' });
  }
  clock.advance(14999);
  assert.equal(latest().state, 'live');
  assert.equal(latest().stamp, 0);
  clock.advance(1);
  assert.equal(latest().state, 'stale');
  assert.equal(latest().busy, false);
  assert.deepEqual(latest().rows, rows);
  send({ state: 'live' });
  send({ state: 'live' });
  assert.equal(requests(), 1);
  assert.equal(latest().state, 'stale');
  send({ state: 'live', rows: [] });
  assert.equal(latest().state, 'live');
  assert.equal(latest().stamp, 39000);
  assert.deepEqual(latest().rows, []);
});

test('同一帧含估算行和交易所原值时，只标注实际参与估算的行', async () => {
  const { streams, feed, latest } = setup();
  await feed.start('summary');
  const row = { instId: 'BTC-USDT-SWAP', size: '2', ccy: 'USDT', upl: '1' };
  streams[0].send({ state: 'live', estimated: true, rows: [
    { ...row, direction: 'short', estimated: true }, { ...row, direction: 'long' },
  ] });
  const { rows, estimated } = latest();
  const [long, short] = positionLines(rows, estimated).get('BTC');
  assert.equal(long.text, '多 +1');
  assert.equal(short.text, '空 ≈+1');
});

test('重连不清空已有订单，快照降级显示提示，失败后不以空列表或状态覆盖旧数据', async () => {
  const { streams, feed, latest } = setup();
  await feed.start('orders');
  const [{ send }] = streams;
  const rows = [{ key: 'order' }];
  send({ state: 'live', rows });
  send({ state: 'fallback', message: '重连中' });
  assert.deepEqual(latest().rows, rows);
  assert.equal(latest().error, '重连中');
  send({ state: 'fallback', rows, message: '暂用快照' });
  assert.equal(latest().state, 'fallback');
  assert.equal(latest().error, '暂用快照');
  await feed.refresh();
  send({ state: 'stale', rows: [], message: '数据不完整' });
  send({ state: 'connecting' });
  send({ state: 'live' });
  assert.equal(latest().state, 'stale');
  assert.equal(latest().busy, false);
  assert.equal(latest().error, '数据不完整');
  assert.deepEqual(latest().rows, rows);
  send({ state: 'live', rows: [] });
  assert.equal(latest().error, '');
  assert.deepEqual(latest().rows, []);
});

test('首次等待和手动刷新即使只收到心跳，超时后仍可重试', async () => {
  const { streams, feed, latest, clock, requests } = setup();
  await feed.start('positions');
  const [{ send }] = streams;
  clock.advance(8000);
  send({ state: 'live' });
  clock.advance(7000);
  assert.equal(latest().state, 'stale');
  assert.equal(latest().busy, false);
  send({ state: 'live', rows: [] });
  await feed.refresh();
  clock.advance(8000);
  send({ state: 'live' });
  clock.advance(7000);
  assert.equal(latest().busy, false);
  assert.equal(latest().state, 'stale');
  await feed.refresh();
  assert.equal(requests(), 2);
});

test('切页、隐藏、重开后丢弃旧通道的迟到消息，当前凭据失效只处理一次', async () => {
  const { clock, streams, feed, latest, closed, requests } = setup();
  await feed.start('positions');
  await feed.start('algos');
  feed.stop();
  await feed.start('positions');
  streams[2].send({ state: 'live', rows: [{ key: 'new' }] });
  streams[1].send({ state: 'closed', message: '过期错误' });
  streams[0].send({ state: 'live', rows: [{ key: 'old' }] });
  assert.deepEqual(latest().rows, [{ key: 'new' }]);
  assert.deepEqual(closed, []);
  streams[2].send({ state: 'closed', message: '凭据失效' });
  streams[2].send({ state: 'closed', message: '重复' });
  assert.deepEqual(closed, ['凭据失效']);
  clock.advance(60000);
  await feed.refresh();
  assert.equal(requests(), 0);
});

test('启动或刷新命令失败时结束当前流，交由页面复核连接状态', async () => {
  const closed = [];
  const feed = createAccountFeed({
    async subscribe(name, send) {
      if (name === 'orders') throw '订阅失败';
      send({ state: 'live', rows: [] });
    },
    async requestRefresh() { throw '刷新失败'; },
    onClosed: message => closed.push(message),
    render() {},
  });
  await feed.start('orders');
  await feed.start('positions');
  await feed.refresh();
  assert.deepEqual(closed, ['订阅失败', '刷新失败']);
});

test('仅可见账户页或默认看板的开启摘要触发查询，其他弹窗与隐蔽模式遮蔽', () => {
  const defaults = { visible: true, requested: 'orders', mode: 'default', summary: true };
  assert.equal(accountTarget(defaults), 'summary');
  assert.equal(accountTarget({ ...defaults, summary: false }), '');
  assert.equal(accountTarget({ ...defaults, panel: 'settings' }), '');
  assert.equal(accountTarget({ ...defaults, panel: 'account', summary: false }), 'orders');
  assert.equal(accountTarget({ ...defaults, panel: 'account', visible: false }), '');
  for (const mode of ['subtle', 'strip', 'trace']) assert.equal(accountTarget({ ...defaults, mode }), '');
});

test('摘要依据仓位标识保留选中项，允许手动循环，移除后选取有效仓位', () => {
  const a = { instId: 'BTC-USDT-SWAP', direction: 'long', key: 'a' };
  const b = { instId: 'BTC-USDT-SWAP', direction: 'short', key: 'b' };
  const c = { instId: 'ETH-USD-271231', direction: 'short', key: 'c' };
  const rows = [c, a, b];
  assert.deepEqual(selectPosition(rows, null), { row: a, index: 1 });
  assert.equal(selectPosition(rows, 'a', -1).row, c);
  assert.equal(selectPosition(rows, 'c', 1).row, a);
  assert.equal(selectPosition(rows.reverse(), 'b').row, b);
  assert.equal(selectPosition([a, c], 'b').row, a);
  assert.equal(selectPosition([], 'a').row, null);
});

test('浮盈亏与收益率保留十进制原始精度、币种、正负方向和缺失值', () => {
  assert.equal(compactPnl({ upl: '1.23', ccy: 'USDT' }), '+1.23 USDT');
  assert.equal(compactPnl({ upl: '-1.2345678999990123', ccy: 'USDT' }), '-1.2346 USDT');
  assert.equal(compactPnl({ upl: '0.0000000000000001', ccy: 'BTC' }), '≈+1e-16 BTC');
  assert.equal(displayPnl({ upl: '12.39415', ccy: 'USDT' }), '+12.3942 USDT');
  assert.equal(displayPnl({ upl: '-0.0068949946328489', ccy: 'ETH' }), '-0.00689499 ETH');
  assert.equal(displayPnl({ upl: '0.0000000000000001', ccy: 'BTC' }), '+0.0000000000000001 BTC');
  assert.equal(displayRatio('4.75066391102918'), '+4.75%');
  assert.equal(displayRatio('-8.5509977106074'), '-8.55%');
  assert.equal(displayRatio('-0.00000012345'), '-0.00000012%');
  assert.equal(displayRatio(''), '—');
  assert.equal(pnl({ upl: '0.0000000000000000001', ccy: 'BTC' }), '+0.0000000000000000001 BTC');
  assert.equal(pnl({ upl: '-0.005', ccy: 'ETH' }), '-0.005 ETH');
  assert.equal(pnl({ upl: '0', ccy: 'USDT' }), '0 USDT');
  assert.equal(pnl({ upl: '', ccy: 'BTC' }), '—');
  assert.equal(pnl({ upl: '12', ccy: '' }), '—');
  assert.equal(signed('2.5', '%'), '+2.5%');
  assert.equal(tone('-0.001'), 'down');
  assert.equal(tone('0'), '');
  assert.equal(tone('0.001'), 'up');
});

test('首页按币种分组，多头在上，空头在下，盈亏颜色取决于实际盈亏，估算与单位可识别', () => {
  const row = { instId: 'BTC-USDT-SWAP', size: '2', ccy: 'USDT' };
  const lines = positionLines([
    { ...row, direction: 'short', upl: '12.31415', estimated: true },
    { ...row, direction: 'long', upl: '-1.65', estimated: false },
    { ...row, instId: 'ETH-USD-270326', ccy: 'ETH', direction: 'short', upl: '-0.006783213456' },
  ], true);
  const [long, short] = lines.get('BTC');
  assert.equal(long.text, '多 −1.65');
  assert.equal(long.tone, 'down');
  assert.equal(short.text, '空 ≈+12.31');
  assert.equal(short.tone, 'up');
  assert.match(short.detail[0], /BTC-USDT-SWAP · 空头 · 2 张 · \+12\.31415 USDT · 按标记价估算/);
  assert.equal(lines.get('ETH')[0].text, '空 ≈−0.0068');
  assert.match(lines.get('ETH')[0].detail[0], /-0\.006783213456 ETH/);
});

test('同方向多笔同币种精确相抵，跨币种保留逐笔提示，数据缺失不展示部分合计', () => {
  const row = { instId: 'BTC-USDT-SWAP', direction: 'long', size: '1', ccy: 'USDT', upl: '9007199254740993.0000000000000001' };
  const hedge = { ...row, instId: 'BTC-USDT-270326', upl: '-9007199254740993' };
  const [total] = positionLines([row, hedge]).get('BTC');
  assert.equal(total.text, '多 +1e-16');
  assert.equal(total.detail[0], '多头合计 +0.0000000000000001 USDT');
  const [different] = positionLines([row, { ...hedge, instId: 'BTC-USD-270326', upl: '0.5', ccy: 'BTC' }]).get('BTC');
  assert.equal(different.text, '多 2 币种');
  assert.equal(different.tone, '');
  assert.equal(different.detail.length, 2);
  assert.match(different.detail[0], /USDT$/);
  assert.match(different.detail[1], /0.5 BTC$/);
  assert.equal(positionLines([row, { ...hedge, upl: '' }]).size, 0);
  assert.equal(positionLines([{ ...row, ccy: '' }]).size, 0);
  assert.equal(positionLines([]).size, 0);
});

// 用隔离的窗口对象执行现有设置脚本，覆盖异步存盘失败和交错操作。
async function settings(initial, save) {
  const nodes = new Map();
  function get(name) {
    if (!nodes.has(name)) {
      const node = Object.assign(new EventTarget(), {
        dataset: {}, style: { setProperty() {} }, setAttribute() {}, querySelectorAll: () => [],
      });
      nodes.set(name, node);
    }
    return nodes.get(name);
  }
  const document = Object.assign(get('document'), { body: get('body'), documentElement: get('html'), querySelector: get });
  const window = get('window');
  const saved = { showChange: true, presentation: 'default', ...initial };
  const patches = [];
  const savedModes = [];
  window.addEventListener('tick-summary-change', () => savedModes.push(document.body.dataset.showPositionSummary));
  window.__TAURI__ = {
    event: { listen() {} },
    core: { async invoke(command, args) {
      if (command === 'display_prefs') return { ...saved };
      if (command === 'set_display_prefs') {
        patches.push(args.prefs);
        await save(args.prefs);
        return { ...Object.assign(saved, args.prefs) };
      }
      return {};
    } },
  };
  vm.runInNewContext(await readFile(new URL('../../ui/window.js', import.meta.url), 'utf8'), {
    window, document, navigator: {}, Event,
  });
  await window.tickWindowSettingsSaved();
  return {
    savedModes, patches, get,
    toggle(id, checked) { const el = get(id); el.checked = checked; el.dispatchEvent(new Event('change')); },
    settled: () => window.tickWindowSettingsSaved(),
  };
}

test('显示开关只写自身字段，旧配置默认关闭，连续切换不会短暂恢复持仓', async () => {
  const prefs = await settings({}, async () => {});
  assert.equal(prefs.get('#show-position-summary').checked, false);
  prefs.toggle('#show-position-summary', true);
  prefs.toggle('#show-change', false);
  prefs.toggle('#show-position-summary', false);
  await prefs.settled();
  assert.deepEqual(prefs.savedModes, ['false']);
  assert.deepEqual(prefs.patches.map(patch => Object.keys(patch)), [['showPositionSummary'], ['showChange'], ['showPositionSummary']]);
  assert.equal(prefs.get('#show-change').checked, false);
});

test('防截图保护默认关闭，连续操作只保存自身字段，持仓保持显示', async () => {
  const prefs = await settings({ showPositionSummary: true }, async () => {});
  const control = prefs.get('#screenshot-protection');
  assert.equal(control.disabled, false);
  assert.equal(control.checked, false);
  prefs.toggle('#screenshot-protection', true);
  prefs.toggle('#show-change', false);
  prefs.toggle('#screenshot-protection', false);
  await prefs.settled();
  assert.equal(control.checked, false);
  assert.deepEqual(prefs.patches.map(p => JSON.stringify(p)),
    ['{"screenshotProtection":true}', '{"showChange":false}', '{"screenshotProtection":false}']);
  assert.deepEqual(prefs.savedModes, ['true']);
  assert.equal(prefs.get('#show-position-summary').checked, true);
  assert.equal(prefs.get('#show-change').checked, false);
});

test('恢复防截图偏好，保存失败时回退并提示，重试成功清除提示', async () => {
  let fail = true;
  const prefs = await settings({ screenshotProtection: true }, async () => {
    if (fail) throw Error('写入失败');
  });
  const control = prefs.get('#screenshot-protection');
  assert.equal(control.checked, true);
  prefs.toggle('#screenshot-protection', false);
  await prefs.settled();
  assert.equal(control.checked, true);
  assert.match(prefs.get('#screenshot-save-error').textContent, /保存失败/);
  fail = false;
  prefs.toggle('#screenshot-protection', false);
  await prefs.settled();
  assert.equal(control.checked, false);
  assert.equal(prefs.get('#screenshot-save-error').textContent, '');
  assert.deepEqual(prefs.savedModes, ['false']);
});

test('摘要保存失败时保持遮蔽，其他显示设置的成功回执不能恢复敏感内容', async () => {
  for (const initial of [false, true]) {
    const prefs = await settings({ showPositionSummary: initial }, async patch => {
      if ('showPositionSummary' in patch) throw Error('无法保存');
    });
    prefs.toggle('#show-position-summary', !initial);
    assert.equal(prefs.savedModes.at(-1), 'false');
    prefs.toggle('#show-change', false);
    await prefs.settled();
    assert.equal(prefs.get('#show-position-summary').checked, false);
    assert.equal(prefs.savedModes.at(-1), 'false');
    assert.match(prefs.get('#summary-save-error').textContent, /重启/);
  }
});
