import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {renderTrend, priceText, alertDraft} from '../../ui/trend-view.mjs';
import {sample} from '../fixtures/trend-samples.mjs';
import {analyzeHourly} from '../../ui/generated/trend-engine.mjs';

// Minimal document stub: renderTrend only builds elements with text, classes and click handlers.
const node = tag => ({
  tag, children: [], textContent: '', className: '', type: undefined, hidden: false,
  dataset: {}, onclick: null,
  append(...kids) { this.children.push(...kids); },
  replaceChildren() { this.children = []; },
  setAttribute(key, value) { this[key] = value; },
});
globalThis.document = {createElement: node};

function walk(root) {
  const out = [];
  for (const child of root.children) {
    out.push(child);
    out.push(...walk(child));
  }
  return out;
}
function analyze(name, args) {
  const {symbol, closedAtMs, candles} = sample(...args);
  return {result: analyzeHourly(symbol, candles, closedAtMs), closedAtMs};
}

test('each plan level offers an alert prefill bound to its side, level and shown price', () => {
  const {result, closedAtMs} = analyze('long', [0.06, 800, 0]);
  const asked = [];
  const container = node('section');
  renderTrend(container, {state: 'ready', result}, () => {}, draft => asked.push(draft));
  const buttons = walk(container).filter(n => n.textContent === '设提醒');
  assert.equal(buttons.length, 6); // main plan 3 + backup plan 3
  for (const button of buttons) button.onclick();
  assert.equal(asked.length, 6);
  const byTitle = new Map(asked.map(d => [d.title, d]));
  const main = result.forecast.direction;
  const stop = byTitle.get((main === 'long' ? '做多' : '做空') + '止损');
  assert.deepEqual(
    {symbol: stop.symbol, side: stop.side, level: stop.level, kind: stop.kind, comparison: stop.comparison},
    {symbol: result.symbol, side: main, level: 'stop', kind: 'stopLoss',
      comparison: main === 'long' ? 'atOrBelow' : 'atOrAbove'});
  assert.equal(stop.target, priceText(result.forecast[main].invalidationPrice));
  assert.deepEqual(stop.origin,
    {side: main, interval: '1h', closedAtMs, level: 'stop'});
  const tp2 = byTitle.get((main === 'long' ? '做多' : '做空') + '第二止盈');
  assert.deepEqual(
    {level: tp2.level, kind: tp2.kind, comparison: tp2.comparison, target: tp2.target},
    {level: 'tp2', kind: 'takeProfit',
      comparison: main === 'long' ? 'atOrAbove' : 'atOrBelow',
      target: priceText(result.forecast[main].targets[1].price)});
  const other = main === 'long' ? 'short' : 'long';
  const backup = asked.filter(d => d.side === other);
  assert.equal(backup.length, 3);
  assert.ok(backup.every(d => d.origin.side === other && d.origin.closedAtMs === closedAtMs));
});

test('short plan flips the comparison while keeping the shown decimal text', () => {
  const {result} = analyze('short', [0.06, 800, 10]);
  const asked = [];
  const container = node('section');
  renderTrend(container, {state: 'ready', result}, () => {}, draft => asked.push(draft));
  for (const button of walk(container).filter(n => n.textContent === '设提醒')) button.onclick();
  assert.equal(asked.length, 6);
  const short = result.forecast.short;
  const stop = asked.find(d => d.side === 'short' && d.level === 'stop');
  assert.deepEqual({comparison: stop.comparison, kind: stop.kind},
    {comparison: 'atOrAbove', kind: 'stopLoss'});
  assert.equal(stop.target, priceText(short.invalidationPrice));
  const tp1 = asked.find(d => d.side === 'short' && d.level === 'tp1');
  assert.equal(tp1.comparison, 'atOrBelow');
  assert.equal(tp1.target, priceText(short.targets[0].price));
});

test('neutral and insufficient results offer no prefilled alerts', () => {
  for (const [name, args] of [['neutral', [0.06, 800, 8]], ['insufficient', [0, 8, 0]]]) {
    const {result} = analyze(name, args);
    const container = node('section');
    renderTrend(container, {state: 'ready', result}, () => {}, () => assert.fail('should not ask'));
    assert.equal(walk(container).filter(n => n.textContent === '设提醒').length, 0);
  }
});

test('draft keeps one decimal text for display and save', () => {
  const {result, closedAtMs} = analyze('long', [0.06, 800, 0]);
  const price = result.forecast.long.targets[0].price;
  const draft = alertDraft(result.symbol, 'long', 'tp1', price, closedAtMs);
  assert.equal(draft.target, priceText(price));
  assert.equal(draft.target, String(parseFloat(draft.target)));
  assert.equal(alertDraft('ETHUSDT', 'short', 'tp2', 98, 3_600_000).comparison, 'atOrBelow');
  assert.equal(alertDraft('ETHUSDT', 'short', 'stop', 104, 3_600_000).comparison, 'atOrAbove');
});

test('a usable hourly tail remains visible when complete four-hour parents are insufficient', () => {
  const {result, closedAtMs} = analyze('gap', [0.06, 48, 0]);
  assert.equal(result.forecast.status, 'ready');
  assert.equal(result.higherCount, 0);
  const container = node('section');
  renderTrend(container, {state:'ready', result:{...result, gapBeforeMs:closedAtMs - 48 * 3_600_000}}, () => {});
  const labels = walk(container).map(n => n.textContent);
  assert.ok(labels.some(t => t.startsWith('1 小时 · ') && !t.includes('数据不足')));
  assert.ok(labels.includes('4 小时 · 数据不足'));
  assert.ok(labels.some(t => t.includes('连续的 48 根')));
});
