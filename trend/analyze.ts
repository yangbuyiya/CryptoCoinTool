import { analyze } from '../vendor/trend-workbench/chan.ts';
import { buildForecast } from '../vendor/trend-workbench/forecast.ts';
import { deriveHigherFromPrimary } from '../vendor/trend-workbench/higher-from-primary.ts';
import type { Candle, MarketData } from '../vendor/trend-workbench/market-types.ts';

export function analyzeHourly(symbol: string, bars: Candle[], closedAtMs: number) {
  const candles = bars.map(bar => ({ ...bar, closed: true }));
  const data: MarketData = {
    instrument: { id: 'crypto:' + symbol, market: 'crypto', symbol, name: symbol, exchange: 'Binance', currency: 'USDT' },
    candles, interval: '1h', asOf: new Date(closedAtMs).toISOString(), source: 'Binance',
    adjustment: 'unadjusted', warnings: [], availableIntervals: ['1h'], delayNotice: '',
  };
  const context = { market: data.instrument.market, symbol, interval: data.interval, source: data.source, adjustment: data.adjustment };
  const higher = deriveHigherFromPrimary(data);
  const analysis = analyze(candles, {
    penMode: 'new', skipCalibration: true, skipTradePlans: true,
    context: { ...context, higher: higher ? { interval: '4h', status: 'ready', data: higher } : { interval: '4h', status: 'error' } },
  });
  const forecast = buildForecast(candles, analysis, { ...context, asOf: closedAtMs / 1000 });
  return { symbol, closedAtMs, count: candles.length, higherCount: higher?.candles.length ?? 0,
    macd: analysis.macd, strokes: analysis.strokes, segments: analysis.segments, centers: analysis.centers,
    signals: analysis.signals, fractals: analysis.fractals,
    higherDirection: analysis.confluence?.higher.status === 'ready' ? analysis.confluence.higher.direction : null,
    higherCloseMs: higher ? (higher.candles.at(-1)!.time + 14400) * 1000 : null, forecast };
}
