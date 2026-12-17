import { exchangeName } from './exchange.mjs';

export const labels = { buy: '买入价', takeProfit: '止盈价', stopLoss: '止损价' };
export const signOf = { atOrBelow: '≤', atOrAbove: '≥' };

export function comparisonFor(kind, side) {
  const above = (kind === 'takeProfit' && side === 'long') || (kind === 'stopLoss' && side === 'short');
  return above ? 'atOrAbove' : 'atOrBelow';
}

export function sideOf(rule) {
  if (rule.kind === 'buy') return null;
  // 老档位只记录了比较符和可选的趋势方案。
  return rule.side ?? rule.origin?.side
    ?? (rule.comparison === comparisonFor(rule.kind, 'short') ? 'short' : 'long');
}

export function ruleLabel(rule) {
  if (rule.kind === 'buy') return labels.buy;
  const side = sideOf(rule) === 'short' ? '做空' : '做多';
  const level = { stop: '止损', tp1: '第一止盈', tp2: '第二止盈' }[rule.origin?.level];
  return side + (level ?? labels[rule.kind]);
}

export function sourceLabel(pair, source = 'spot') {
  if (source === 'spot') return exchangeName(pair) + ' 现货 · 最新价';
  if (source === 'okxMark') return 'OKX 永续 · 标记价';
  if (source === 'okxLast') return 'OKX 永续 · 合约最新价';
  return '未知价格来源';
}

// 预览、保存使用同一份条件。买入价不带方向，方案的方向由原始信号决定。
export function alertCondition(rule = { kind: 'buy' }, choice = {}) {
  const origin = rule.origin ?? null;
  const kind = origin ? rule.kind : choice.kind ?? rule.kind;
  if (kind === 'buy') return { kind, source: 'spot', side: null, comparison: 'atOrBelow', origin: null };
  const side = origin?.side ?? choice.side ?? sideOf(rule) ?? 'long';
  let source = choice.source ?? rule.source ?? 'spot';
  if (choice.market === 'spot') source = 'spot';
  if (choice.market === 'perpetual' && source === 'spot') source = 'okxMark';
  return { kind, source, side, comparison: comparisonFor(kind, side), origin };
}
