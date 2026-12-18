import { pnl } from '../../account-controller.mjs';

// 身份按合约完整代码匹配。双交易所自选可以指向同一个公开永续市场。
export function chartAccess(view, history, prefs) {
  if (!prefs?.enabled || history || !view?.entry || !['ready', 'waiting'].includes(view.state)) return;
  const prefix = { okxMark: 'okx:mark:', okxLast: 'okx:last:' }[view.source];
  if (!prefix || !view.ownerSymbol || !view.symbol.startsWith(prefix)) return;
  const instrument = view.symbol.slice(prefix.length);
  if (!/^[^:\s-]+-USDT-SWAP$/.test(instrument)) return;
  const pages = [];
  if (prefs.entry || prefs.pnl || prefs.liquidation) pages.push('positions');
  if (prefs.orders || prefs.tp || prefs.sl) pages.push('orders', 'algos');
  if (!pages.length) return;
  return { owner: view.ownerSymbol, instrument, pages,
    key: [view.ownerSymbol, view.symbol, view.interval, JSON.stringify(prefs)].join('/') };
}

const actions = { openLong: '买入开多', closeLong: '卖出平多', openShort: '卖出开空', closeShort: '买入平空' };
const caption = parts => parts.filter(Boolean).join(' · ');
const margin = mode => ({ cross: '全仓', isolated: '逐仓' })[mode];
const fixedPrice = value => Number.isFinite(+value) && +value > 0 ? +value : null;

export function chartItems(page, rows) {
  const items = [];
  for (const [index, row] of rows.entries()) {
    if (page === 'positions') {
      const side = row.direction === 'long' ? '多' : '空';
      const tone = row.direction === 'long' ? 'up' : 'down';
      const prefix = caption([side + '仓', margin(row.mgnMode)]);
      const profit = 'upl' in row ? (row.estimated ? '估算浮盈亏 ' : '浮盈亏 ') + pnl(row) : '';
      const entry = fixedPrice(row.avgPx);
      if (entry || profit) {
        items.push({ price: entry, tone, position: true, short: caption([side, entry && row.avgPx, profit && (row.estimated ? '≈' : '') + pnl(row)]),
          text: caption([prefix, entry && '均价 ' + row.avgPx, profit]) });
      }
      if (fixedPrice(row.liqPx)) {
        items.push({ price: +row.liqPx, tone: 'amber', short: side + ' 强平 ' + row.liqPx,
          text: caption([prefix, '预估强平 ' + row.liqPx]) });
      }
      continue;
    }
    const action = actions[row.action] || caption([row.side === 'sell' ? '卖出' : '买入', row.posSide === 'net' && '净仓']);
    const desc = caption([(page === 'orders' ? '普通' : '策略') + ' ' + (index + 1), action,
      margin(row.mgnMode), row.closeAll ? '全平' : row.size && row.size + ' 张', row.state === 'pause' && '已暂停']);
    if ('px' in row && +row.remaining > 0) {
      const price = fixedPrice(row.px);
      items.push({ price, tone: 'link', short: action + ' ' + row.px,
        text: caption([desc, price ? '委托价 ' + row.px : '无固定委托价', '剩余 ' + row.remaining + ' 张']) });
    }
    for (const plan of row.plans || []) {
      const tone = { tp: 'up', sl: 'amber', orders: 'link' }[plan.category];
      items.push({ price: row.state === 'pause' ? null : fixedPrice(plan.price), tone,
        short: plan.label, text: caption([desc, plan.label]) });
    }
  }
  return items;
}

// 只在价格轴真实范围内画线。相邻价签折叠，但保留各自的真实价格和明细。
export function groupItems(items, geom) {
  const groups = [];
  for (const item of items.filter(i => i.price && i.price >= geom.low && i.price <= geom.high)
    .sort((a,b) => b.price - a.price)) {
    const at = geom.y(item.price);
    const last = groups.at(-1);
    if (last && at - last.at < 22) last.items.push(item);
    else groups.push({ at, items: [item] });
  }
  return groups;
}
