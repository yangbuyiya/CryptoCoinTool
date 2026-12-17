import { test } from 'node:test';
import assert from 'node:assert/strict';
import { feedStatus, pairLabel, quoteNote, showSources, spotSource } from '../../ui/exchange.mjs';
import { createSnapshotStore } from '../../ui/trend-controller.mjs';
import { groupRules } from '../../ui/chart-alerts.mjs';

const binance = { base: 'BTC', quote: 'USDT', symbol: 'BTCUSDT', exchange: 'binance' };
const okx = { ...binance, symbol: 'BTC-USDT', exchange: 'okx' };

test('交易所标识区分同币种，纯币安自选保留紧凑显示', () => {
  assert.equal(pairLabel(binance, showSources([binance])), 'BTC / USDT');
  const mixed = showSources([binance, okx]);
  assert.equal(pairLabel(binance, mixed), 'BTC / USDT · Binance');
  assert.equal(pairLabel(okx, mixed), 'BTC / USDT · OKX');
  assert.equal(spotSource({ symbol: 'BTC-USDT' }), 'OKX 现货 · USDT');
  assert.equal(spotSource({ symbol: 'BTCUSDT' }), 'Binance 现货 · USDT');
});

test('单个行情源断流或使用快照时，不将整组误报为断流或实时', () => {
  const live = { connection: 'live', price: '101.10' };
  const offline = { connection: 'offline', stale: true, price: '100.90' };
  const snapshot = { connection: 'snapshot', price: '100.91' };
  for (const rows of [[live, offline], [offline, live]]) {
    assert.deepEqual(feedStatus(rows), { label: '部分重连', anyOffline: true, allOffline: false });
  }
  assert.equal(feedStatus([offline, offline]).allOffline, true);
  assert.equal(feedStatus([snapshot, live]).label, '部分快照');
  assert.equal(quoteNote(live, 'Binance'), 'Binance');
  assert.equal(quoteNote(offline, 'OKX'), 'OKX · 非实时');
  assert.equal(quoteNote(snapshot, 'OKX'), 'OKX · 快照');
});

test('同币种的收盘缓存、时钟与提醒线按交易所隔离', async () => {
  const hour = 3600000;
  const now = 20 * hour;
  let requests = 0;
  const store = createSnapshotStore({
    now: () => now,
    async fetchHistory(symbol) {
      requests++;
      const closedAtMs = symbol === okx.symbol ? now : now - hour;
      return {
        symbol, closedAtMs,
        serverTimeMs: symbol === okx.symbol ? now + 500 : now - 500,
        candles: [{ time: (closedAtMs - hour) / 1000 }],
      };
    },
    calculate: symbol => ({ symbol }),
  });
  const read = pair => store.read(pair.symbol, '1h', () => true);
  const a = await read(binance), b = await read(okx);
  assert.notEqual(a, b);
  assert.equal(store.exchangeNow('ETHUSDT'), now - 500);
  assert.equal(store.exchangeNow('ETH-USDT'), now + 500);
  assert.equal(await read(binance), a);
  assert.equal(await read(okx), b);
  assert.equal(requests, 2);
  const rules = [binance, okx].map((pair, id) => ({ id, pair, status: 'enabled', target: '100' }));
  assert.deepEqual(groupRules(okx.symbol, rules), groupRules(okx.symbol, [rules[1]]));
  assert.equal(groupRules(binance.symbol, [rules[1]]).length, 0);
});
