// An hourly series with repeatable swings, daily UTC boundaries and a fixed cutoff at 11:00.
export function sample(drift, count = 800, phase = 0) {
  const closedAtMs = Date.UTC(2026, 0, 5, 11);
  const value = i => 140 + i * drift + 4 * Math.sin((i + phase) / 7) + 1.5 * Math.cos((i + phase) / 17);
  const candles = Array.from({length: count}, (_, i) => {
    const open = value(i - 1), close = value(i);
    return {time: closedAtMs / 1000 - (count - i) * 3600, open, close,
      high: Math.max(open, close) + .7, low: Math.min(open, close) - .6, volume: 20 + i % 13};
  });
  return {symbol: 'ETHUSDT', closedAtMs, candles};
}
