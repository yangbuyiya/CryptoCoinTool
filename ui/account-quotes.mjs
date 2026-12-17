import { h } from './presentation/dom.mjs';
import { pnl, tone } from './account-controller.mjs';

const sides = { long: '多', short: '空' };

// 仅对同方向、同结算币种的十进制盈亏求和。先统一小数位，避免大额盈亏相抵时丢失尾数。
function sum(rows) {
  if (rows.length === 1) return rows[0].upl;
  const parts = rows.map(row => row.upl.split('.'));
  const scale = Math.max(...parts.map(([, fraction = '']) => fraction.length));
  const total = parts.reduce((n, [whole, fraction = '']) =>
    n + BigInt(whole + fraction.padEnd(scale, '0')), 0n);
  if (!scale) return String(total);
  const digits = String(total < 0n ? -total : total).padStart(scale + 1, '0');
  const fraction = digits.slice(-scale).replace(/0+$/, '');
  return (total < 0n ? '-' : '') + digits.slice(0, -scale) + (fraction && '.' + fraction);
}

// 行情和涨跌幅保留原宽度。行内最多显示六个数字或符号，完整数值和单位见逐笔提示。
function amount(upl, estimated) {
  const n = Math.abs(Number(upl));
  let value = String(n);
  for (let digits = 4; value.length > 6 && digits >= 2; digits--) {
    value = String(Number(n.toPrecision(digits)));
  }
  if (value.length > 6) value = n.toExponential(1).replace('.0e', 'e').replace('e+', 'e');
  return (estimated ? '≈' : '') + (n ? upl.startsWith('-') ? '−' : '+' : '') + value;
}

function line(direction, rows, estimated) {
  const calculated = rows.some(row => row.estimated ?? estimated);
  const currencies = new Set(rows.map(row => row.ccy));
  const multiple = currencies.size > 1;
  const total = multiple ? '' : sum(rows);
  const quantity = multiple ? currencies.size + ' 币种' : amount(total, calculated);
  const detail = rows.map(row => [
    row.instId, sides[direction] + '头', row.size + ' 张', pnl(row),
    (row.estimated ?? estimated) && '按标记价估算',
  ].filter(Boolean).join(' · '));
  if (rows.length > 1 && !multiple) {
    detail.unshift(sides[direction] + '头合计 ' + pnl({ upl: total, ccy: rows[0].ccy }));
  }
  return { direction, text: sides[direction] + ' ' + quantity, tone: tone(total), detail };
}

export function positionLines(rows, estimated) {
  const groups = new Map();
  for (const row of rows) {
    if (!Object.hasOwn(sides, row.direction) || !row.instId?.includes('-')) continue;
    const base = row.instId.split('-')[0];
    if (!groups.has(base)) groups.set(base, { long: [], short: [] });
    groups.get(base)[row.direction].push(row);
  }
  const lines = new Map();
  for (const [base, group] of groups) {
    const result = [];
    for (const direction of Object.keys(sides)) {
      const entries = group[direction];
      // 缺失一笔时不展示该方向的部分合计。
      if (!entries.length || !entries.every(row => row.ccy && /^-?\d+(?:\.\d+)?$/.test(row.upl))) continue;
      result.push(line(direction, entries, estimated));
    }
    if (result.length) lines.set(base, result);
  }
  return lines;
}

function update(button, lines, state) {
  let slot = button.querySelector('.quote-positions');
  if (!lines) {
    if (slot) {
      slot.remove();
      button.removeAttribute('aria-description');
    }
    return;
  }
  if (!slot) {
    slot = h('span', { class: 'quote-positions' });
    button.insertBefore(slot, button.querySelector('.quote-price'));
  }
  const source = state === 'live' ? '实时' : '快照';
  const title = ['OKX 合约浮盈亏 · ' + source, ...lines.flatMap(row => row.detail)].join('\n');
  if (slot.title !== title) {
    slot.title = title;
    button.setAttribute('aria-description', title);
  }
  for (const [i, row] of lines.entries()) {
    const el = slot.children[i] ?? slot.appendChild(h('span', {}));
    if (el.dataset.direction !== row.direction) el.dataset.direction = row.direction;
    if (el.dataset.tone !== row.tone) el.dataset.tone = row.tone;
    if (el.textContent !== row.text) el.textContent = row.text;
  }
  while (slot.children.length > lines.length) slot.lastElementChild.remove();
}

// 只更新受保护的默认看板，不把持仓写入现货对象、行情事件或提醒参数。
export function renderQuotePositions(list, rows = [], estimated = false, state) {
  const positions = positionLines(rows, estimated);
  const targets = new Map();
  for (const item of list.children) {
    const button = item.firstElementChild;
    const base = button.querySelector('.ticker').textContent;
    if (!positions.has(base)) {
      update(button, null);
      continue;
    }
    const previous = targets.get(base);
    if (!previous || item.dataset.source === 'OKX') {
      if (previous) update(previous, null);
      targets.set(base, button);
    } else update(button, null);
  }
  for (const [base, button] of targets) update(button, positions.get(base), state);
}
