import { h } from './presentation/dom.mjs';
import { signed, pnl, tone } from './account-controller.mjs';

const names = new Map(Object.entries({
  long: '多头', short: '空头', net: '净持仓', cross: '全仓', isolated: '逐仓',
  buy: '买入', sell: '卖出', live: '未成交', partially_filled: '部分成交', pause: '已暂停',
  openLong: '买入开多', closeLong: '卖出平多', openShort: '卖出开空', closeShort: '买入平空',
  market: '市价', limit: '限价', post_only: '只挂单', fok: '全部成交或取消', ioc: '立即成交并取消剩余',
  optimal_limit_ioc: '市价即时成交并取消剩余', mmp: '做市商保护', mmp_and_post_only: '做市商保护只挂单',
  conditional: '单向止盈止损', oco: '双向止盈止损', trigger: '计划委托', move_order_stop: '移动止盈止损',
}));
const unit = (value, suffix) => value ? value + suffix : '—';
const label = value => names.get(value) || value || '—';
const time = new Intl.DateTimeFormat('zh-CN', { hour12: false, timeStyle: 'medium' });
const dateTime = new Intl.DateTimeFormat('zh-CN', { hour12: false, dateStyle: 'short', timeStyle: 'medium' });
export const updateTime = stamp => stamp == null ? '—' : time.format(stamp);

function write(node, text) {
  if (node.textContent !== text) node.textContent = text;
}

function numberWithDetail(node, text, exact) {
  write(node, text);
  if (node.title !== exact) node.title = exact;
}

const decimal = options => new Intl.NumberFormat('en-US', { useGrouping: false, ...options });
const currency = decimal({ maximumFractionDigits: 4 });
const coin = decimal({ maximumFractionDigits: 8 });
const percent = decimal({ maximumFractionDigits: 2 });
const tiny = decimal({ maximumSignificantDigits: 2 });

// 极小值至少保留两位有效数字。直接格式化交易所十进制串，不改变用于计算或提示的原值。
function format(value, formatter, threshold) {
  if (!value) return '';
  return (Math.abs(Number(value)) < threshold ? tiny : formatter).format(value);
}

export function displayPnl(row) {
  const cash = ['USD', 'USDT', 'USDC'].includes(row.ccy);
  const upl = cash ? format(row.upl, currency, 0.001) : format(row.upl, coin, 0.0000001);
  return pnl({ ccy: row.ccy, upl });
}

export const displayRatio = value => signed(format(value, percent, 0.1), '%');

// 小窗超长数值才改用科学计数，悬停查看原值。
export function compactPnl(row) {
  const value = displayPnl(row);
  if (value.length <= 16 || !row.ccy) return value;
  const n = Number(row.upl);
  if (!Number.isFinite(n) || !n) return value;
  const short = n.toExponential(3).replace(/\.?0+e/, 'e');
  return '≈' + (n > 0 ? '+' : '') + short + ' ' + row.ccy;
}

export function renderSummary(button, row, state, estimated) {
  if (!button.firstElementChild) {
    button.replaceChildren(
      h('span', {}, h('strong', {}), h('b', {})),
      h('span', {}, h('em', {}), h('strong', {})),
    );
  }
  const [header, value] = button.children;
  const mode = state === 'live' ? '实时' : '快照';
  const calc = row.estimated ?? estimated;
  write(header.firstElementChild, row.instId);
  write(header.lastElementChild, label(row.direction) + ' ' + unit(row.size, ' 张'));
  write(value.firstElementChild, mode + (calc ? ' · 估算盈亏' : ' · 浮盈亏'));
  numberWithDetail(value.lastElementChild, compactPnl(row), pnl(row));
  value.lastElementChild.dataset.tone = tone(row.upl);
}

function field(title, value) {
  return h('div', {}, h('dt', {}, title), h('dd', {}, value || '—'));
}

function orderInstrument(row) {
  const action = names.get(row.action) || label(row.side);
  return h('strong', {}, row.instId, h('span', { class: 'account-side', 'data-tone': row.side === 'buy' ? 'up' : 'down' }, action));
}

// 标记价变化时复用原节点，保持展开、滚动和键盘焦点。
function position() {
  const symbol = h('span', {});
  const side = h('span', { class: 'account-side' });
  const amount = h('b', { class: 'account-upl' });
  const terms = h('small', {});
  const ratio = h('small', {});
  const prices = ['开仓均价', '标记价格', '预估强平价'].map(title => field(title));
  const entry = h('details', {},
    h('summary', {}, h('strong', {}, symbol, side), amount, terms, ratio),
    h('dl', {}, prices));
  entry.update = (row, estimated) => {
    write(symbol, row.instId);
    write(side, label(row.direction));
    side.dataset.tone = row.direction === 'long' ? 'up' : 'down';
    numberWithDetail(amount, displayPnl(row), pnl(row));
    amount.dataset.tone = tone(row.upl);
    write(terms, [label(row.mgnMode), unit(row.lever, '×'), unit(row.size, ' 张')].join(' · '));
    const description = (row.estimated ?? estimated) ? '按标记价估算' : '未实现盈亏';
    numberWithDetail(ratio, description + ' · ' + displayRatio(row.uplPercent), signed(row.uplPercent, '%'));
    for (const [i, value] of [row.avgPx, row.markPx, row.liqPx].entries()) {
      write(prices[i].lastElementChild, value || '—');
    }
  };
  return entry;
}

function order(row, algo) {
  const state = algo && row.state === 'live' ? '未触发' : label(row.state);
  const size = row.closeAll ? '全部平仓' : unit(row.size, ' 张');
  const plans = row.plans || [];
  const date = row.cTime && new Date(Number(row.cTime));
  return h('details', {},
    h('summary', {},
      orderInstrument(row),
      h('b', {}, label(row.ordType), ' · ', state),
      h('small', {}, [label(row.posSide), size, row.reduceOnly && '只减仓'].filter(Boolean).join(' · ')),
      h('small', {}, algo ? '触发与执行条件' :
        '已成交 ' + unit(row.filled, ' 张') + (plans.length ? ' · 附带计划' : '')),
    ),
    h('dl', {},
      !algo && [
        field('委托价', row.ordType === 'market' ? '市价' : row.px),
        field('累计成交', unit(row.filled, ' 张')), field('剩余张数', unit(row.remaining, ' 张')),
      ],
      field('委托数量', size), field('只减仓', row.reduceOnly == null ? '—' : row.reduceOnly ? '是' : '否'),
      field('下单时间', date && Number.isFinite(date.getTime()) ? dateTime.format(date) : '—'),
      (algo || plans.length > 0) && h('div', { class: 'account-plans' },
        h('dt', {}, algo ? '触发与执行条件' : '附带计划'),
        (plans.length ? plans : ['—']).map(text => h('dd', {}, text))),
    ),
  );
}

export function renderRows(list, page, rows, target, estimated) {
  const previous = new Map([...list.children].map(detail => [detail.rowKey, detail]));
  const keys = new Set(rows.map(row => row.key));
  const active = document.activeElement;
  const scroll = list.parentElement.scrollTop;
  for (const [key, detail] of previous) if (!keys.has(key)) detail.remove();
  let focus;
  let next = list.firstElementChild;
  for (const row of rows) {
    let entry = previous.get(row.key);
    if (page === 'positions') {
      entry ??= position();
      entry.update(row, estimated);
    } else {
      const signature = JSON.stringify(row);
      if (entry?.signature !== signature) {
        const changed = order(row, page === 'algos');
        if (entry) {
          // 订单只重绘有状态变化的行，保留原 summary 点击和焦点目标。
          entry.firstElementChild.replaceChildren(...changed.firstElementChild.childNodes);
          entry.lastElementChild.replaceWith(changed.lastElementChild);
        } else entry = changed;
        entry.signature = signature;
      }
    }
    entry.rowKey = row.key;
    if (row.key === target) {
      entry.open = true;
      focus = entry;
    }
    if (entry !== next) list.insertBefore(entry, next);
    next = entry.nextElementSibling;
  }
  if (list.parentElement.scrollTop !== scroll) list.parentElement.scrollTop = scroll;
  if (focus) {
    focus.firstElementChild.focus({ preventScroll: true });
    focus.scrollIntoView({ block: 'nearest' });
  } else if (active !== document.activeElement && list.contains(active)) {
    active.focus({ preventScroll: true });
  }
  return Boolean(target && !focus);
}
