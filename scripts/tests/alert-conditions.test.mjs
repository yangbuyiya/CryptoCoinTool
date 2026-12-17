import { test } from 'node:test';
import assert from 'node:assert/strict';
import { alertCondition, ruleLabel, sideOf, signOf, sourceLabel } from '../../ui/alert-conditions.mjs';
import { pricePoller } from '../../ui/alert-prices.mjs';
import { groupRules } from '../../ui/chart-alerts.mjs';
import { alertDraft } from '../../ui/trend-view.mjs';

const binance = { symbol: 'BTCUSDT', exchange: 'binance', base: 'BTC', quote: 'USDT' };
const okx = { ...binance, symbol: 'BTC-USDT', exchange: 'okx' };

test('现货与两种永续报价使用相同的多空判断，旧档位可从比较符还原方向', () => {
  for (const [kind, side, comparison, sign, label] of [
    ['takeProfit', 'long', 'atOrAbove', '≥', '做多止盈价'],
    ['takeProfit', 'short', 'atOrBelow', '≤', '做空止盈价'],
    ['stopLoss', 'long', 'atOrBelow', '≤', '做多止损价'],
    ['stopLoss', 'short', 'atOrAbove', '≥', '做空止损价'],
  ]) {
    const legacy = { kind, comparison };
    assert.equal(sideOf(legacy), side);
    assert.equal(ruleLabel(legacy), label);
    assert.equal(signOf[comparison], sign);
    for (const source of ['spot', 'okxMark', 'okxLast']) {
      const rule = alertCondition({ kind, side, source });
      assert.deepEqual(rule, { kind, side, source, comparison, origin: null });
      assert.deepEqual(alertCondition(rule), rule);
      assert.equal(ruleLabel(rule), label);
    }
  }
});

test('切换 OKX 永续默认标记价，修改多空和档位保留选中的合约最新价，买入强制回到现货', () => {
  const buy = alertCondition();
  assert.deepEqual(buy, { kind: 'buy', side: null, source: 'spot', comparison: 'atOrBelow', origin: null });
  assert.deepEqual(alertCondition(buy, { market: 'perpetual' }), buy);
  const takeProfit = alertCondition(buy, { kind: 'takeProfit' });
  assert.equal(takeProfit.source, 'spot');
  assert.equal(takeProfit.side, 'long');
  const mark = alertCondition(takeProfit, { market: 'perpetual' });
  assert.equal(mark.source, 'okxMark');
  const last = alertCondition(mark, { source: 'okxLast' });
  const short = alertCondition(last, { side: 'short' });
  assert.equal(short.comparison, 'atOrBelow');
  const stop = alertCondition(short, { kind: 'stopLoss' });
  assert.deepEqual(stop, { kind: 'stopLoss', side: 'short', source: 'okxLast', comparison: 'atOrAbove', origin: null });
  const spot = alertCondition(stop, { market: 'spot' });
  assert.equal(spot.source, 'spot');
  assert.equal(alertCondition(spot, { market: 'perpetual' }).source, 'okxMark');
  assert.deepEqual(alertCondition(stop, { kind: 'buy' }), buy);
});

test('趋势草稿和原档位锁定类型与方向，可以显式切换永续基准', () => {
  for (const side of ['short', 'long']) {
    for (const level of ['stop', 'tp1', 'tp2']) {
      const draft = alertDraft(binance.symbol, side, level, 99, 3600000);
      const oldRule = { kind: draft.kind, origin: draft.origin, comparison: draft.comparison };
      assert.equal(sideOf(oldRule), side);
      assert.equal(ruleLabel(oldRule), draft.title);
      assert.deepEqual(alertCondition(draft), alertCondition(oldRule));
      const next = alertCondition(oldRule, { kind: 'buy', side: side === 'long' ? 'short' : 'long', market: 'perpetual' });
      assert.deepEqual(next, { ...oldRule, source: 'okxMark', side });
      assert.equal(alertCondition(next, { source: 'okxLast' }).source, 'okxLast');
    }
  }
});

test('两个现货自选均明确显示真实报价来源，现货 K 线排除同名永续档位', () => {
  assert.equal(sourceLabel(binance), 'Binance 现货 · 最新价');
  assert.equal(sourceLabel(okx), 'OKX 现货 · 最新价');
  for (const pair of [binance, okx]) {
    assert.equal(sourceLabel(pair, 'okxMark'), 'OKX 永续 · 标记价');
    assert.equal(sourceLabel(pair, 'okxLast'), 'OKX 永续 · 合约最新价');
    const spot = { pair, id: 1, status: 'enabled', target: '100' };
    const rules = [spot, ...['spot', 'okxMark', 'okxLast'].map((source, index) => ({ ...spot, id: index + 2, source }))];
    assert.deepEqual(groupRules(pair.symbol, rules)[0].rules.map(r => r.id), [1, 2]);
  }
});

test('输入防抖，切换价格基准、关闭面板时旧回包失效，失败清空报价', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const pending = [], shown = [];
  const poller = pricePoller(key => new Promise((resolve, reject) => pending.push({ key, resolve, reject })),
    price => shown.push(price), 4000);
  poller.start('1', 350);
  t.mock.timers.tick(250);
  poller.start('12', 350);
  t.mock.timers.tick(349);
  assert.equal(pending.length, 0);
  t.mock.timers.tick(1);
  assert.equal(pending[0].key, '12');
  poller.start('okxLast');
  t.mock.timers.tick(1);
  pending[1].resolve('99');
  await Promise.resolve();
  pending[0].resolve('88');
  await Promise.resolve();
  assert.deepEqual(shown, ['99']);
  t.mock.timers.tick(4000);
  assert.equal(pending[2].key, 'okxLast');
  pending[2].reject(new Error('暂无有效报价'));
  await Promise.resolve();
  t.mock.timers.tick(4000);
  poller.stop();
  pending[3].resolve('100');
  await Promise.resolve();
  t.mock.timers.tick(4000);
  assert.deepEqual(shown, ['99', null]);
  assert.equal(pending.length, 4);
});
