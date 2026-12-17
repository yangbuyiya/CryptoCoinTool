// 行情和历史接口均保留原生交易对代码，例 BTCUSDT 与 BTC-USDT。
export function exchangeName({ exchange, symbol = '' }) {
  const venue = exchange ?? (symbol.endsWith('-USDT') ? 'okx' : 'binance');
  return venue === 'okx' ? 'OKX' : 'Binance';
}

// 纯 Binance 自选保留原有的紧凑布局。
export function showSources(pairs) {
  return pairs.some(pair => exchangeName(pair) === 'OKX');
}

export function pairLabel(pair, withSource = true) {
  const label = `${pair.base} / ${pair.quote}`;
  return withSource ? `${label} · ${exchangeName(pair)}` : label;
}

export function spotSource(pair) {
  return `${exchangeName(pair)} 现货 · USDT`;
}

const statuses = { snapshot: '快照', connecting: '连接中', offline: '重连中', live: '实时' };

export function feedStatus(rows) {
  const connections = new Set(rows.map(row => row.connection));
  const anyOffline = connections.has('offline');
  if (connections.size > 1) {
    const label = anyOffline ? '部分重连' : connections.has('connecting') ? '部分连接中' : '部分快照';
    return { label, anyOffline, allOffline: false };
  }
  return { label: statuses[rows[0]?.connection] ?? statuses.connecting, anyOffline, allOffline: anyOffline };
}

export function quoteNote(quote, source) {
  const state = quote?.stale ? '非实时'
    : quote?.connection === 'offline' ? statuses.offline
    : !quote?.price ? '待报价'
    : quote.connection === 'snapshot' && source ? statuses.snapshot : '';
  return [source, state].filter(Boolean).join(' · ');
}
