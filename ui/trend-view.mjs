import { spotSource } from './exchange.mjs';

const direction = { long: '偏多', short: '偏空', neutral: '方向待明' };
const relation = { aligned: '同向', countertrend: '反向', mixed: '方向未一致', unavailable: '依据不足' };
const reasons = {
  'bias-long': '小时结构偏多', 'bias-short': '小时结构偏空', balanced: '多空结构均衡',
  'confluence-aligned': '较大周期同向', 'confluence-opposed': '较大周期反向，方向待确认',
  'structure-insufficient': '结构价位不足，采用波动参考', 'history-insufficient': '可用历史不足',
  'direction-unavailable': '方向所需的历史不足',
};
const source = { 'confirmed-center': '已确认中枢', 'confirmed-stroke': '已确认笔', 'confirmed-fractal': '已确认分型', 'atr-reference': '波动估算' };
export const triggers = { 'close-above':'收盘站上', 'close-below':'收盘跌破',
  'touch-then-close-above':'触及后收盘站上', 'touch-then-close-below':'触及后收盘跌破' };
const names = { long: '做多', short: '做空' };
const kinds = { stop: 'stopLoss', tp1: 'takeProfit', tp2: 'takeProfit' };
const titles = { stop: '止损', tp1: '第一止盈', tp2: '第二止盈' };
const decimal = new Intl.NumberFormat('en-US', {useGrouping:false, maximumSignificantDigits:10});
export const priceText = price => decimal.format(price);
const utc = ms => new Date(ms).toISOString().slice(0,16).replace('T',' ') + ' UTC';

// One saved alert keeps the shown decimal text even after the plan recalculates.
export function alertDraft(symbol, side, level, price, closedAtMs, interval='1h') {
  return { symbol, side, level, closedAtMs,
    kind: kinds[level],
    comparison: (side === 'long') === (level === 'stop') ? 'atOrBelow' : 'atOrAbove',
    target: priceText(price),
    origin: {side, interval, closedAtMs, level},
    title: names[side] + titles[level] };
}

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (className) node.className = className;
  return node;
}
function line(label, text) {
  const row = element('div', null, 'trend-level');
  row.append(element('span', label), element('strong', text));
  return row;
}
function level(label, value) {
  return line(label + ' · ' + source[value.source], priceText(value.price));
}
function alertButton(make, side, key, price) {
  const button = element('button', '设提醒', 'text-button');
  button.type = 'button';
  button.onclick = () => make(side, key, price);
  return button;
}
function plan(sidePlan, make) {
  const box = element('div', null, 'trend-plan');
  const side = sidePlan.side;
  box.append(line('入场区间', priceText(sidePlan.zoneLow) + ' – ' + priceText(sidePlan.zoneHigh)),
    line(triggers[sidePlan.triggerRule], priceText(sidePlan.triggerPrice)));
  const stop = line('止损', priceText(sidePlan.invalidationPrice));
  if (make) stop.append(alertButton(make, side, 'stop', sidePlan.invalidationPrice));
  box.append(stop);
  sidePlan.targets.forEach((t, i) => {
    const key = i === 0 ? 'tp1' : 'tp2';
    const row = level(i === 0 ? '第一止盈' : '第二止盈', t);
    if (make) row.append(alertButton(make, side, key, t.price));
    box.append(row);
  });
  return box;
}
export function renderTrend(container, {result, state, message}, retry, askAlert) {
  container.replaceChildren();
  if (state !== 'ready') {
    const note = element('div', null, 'trend-status');
    note.setAttribute('role', 'status');
    note.append(element('span', message || (state === 'loading' ? '正在读取已收盘 K 线…' : '行情暂不可用')));
    if (state === 'failed' || state === 'stale') {
      const button = element('button', '重试', 'text-button'); button.onclick = retry; note.append(button);
    }
    container.append(note);
  }
  if (!result) return;
  const {forecast:f, count, higherCloseMs, closedAtMs} = result;
  const insufficient = f.status !== 'ready' || count < 35;
  const heading = element('div', null, 'trend-heading');
  const title = element('h3', '1 小时 · ' + (insufficient ? '数据不足' : direction[f.direction]));
  if (!insufficient) title.dataset.side = f.direction;
  heading.append(title, element('small', spotSource(result)));
  container.append(heading, element('time', '收盘 ' + utc(closedAtMs), 'trend-time'));
  const higher = f.timeframeAssessment;
  const background = higher?.higherDirection || result.higherDirection;
  const higherLabel = background ? direction[background] + ' · ' + relation[higher?.status || 'unavailable'] : higherCloseMs ? '方向依据不足' : '数据不足';
  container.append(element('p', '4 小时 · ' + higherLabel + (higherCloseMs ? '　' + utc(higherCloseMs) : ''), 'trend-context'),
    element('p', f.reasonCodes.map(r => reasons[r] || r).join(' · '), 'trend-reasons'));
  if (result.gapBeforeMs) {
    container.append(element('p', '小时历史有缺口，仅使用 ' + utc(result.gapBeforeMs) + ' 起连续的 ' + count + ' 根。', 'trend-reasons'));
  }
  if (insufficient) {
    container.append(element('p', '已收盘 ' + count + ' 根小时 K 线，等待更多历史。', 'muted')); return;
  }
  if (f.direction === 'neutral') {
    const box = element('div', null, 'trend-plan');
    for (const [name,value] of [['参考支撑', f.support], ['参考阻力', f.resistance]]) if (value) box.append(level(name, value));
    container.append(box); return;
  }
  const other = f.direction === 'long' ? 'short' : 'long';
  const make = askAlert && ((s, key, price) => askAlert(alertDraft(result.symbol, s, key, price, closedAtMs)));
  container.append(element('h3', names[f.direction] + '主方案'), plan(f[f.direction], make));
  if (f[other]?.status === 'ready') {
    const details = element('details');
    details.append(element('summary', names[other] + '备选方案'), plan(f[other], make));
    container.append(details);
  }
}
