import { analyze,mergeInclusions } from '../vendor/trend-workbench/chan.ts';
import {buildStrokeCenters} from '../vendor/trend-workbench/center-layers.ts';
export {centerGeometry} from '../vendor/trend-workbench/center-geometry.ts';
import { buildForecast } from '../vendor/trend-workbench/forecast.ts';
import { deriveHigherFromPrimary } from '../vendor/trend-workbench/higher-from-primary.ts';
import type { Candle, MarketData, Interval } from '../vendor/trend-workbench/market-types.ts';
import {higherInterval,candleAvailableAt} from '../vendor/trend-workbench/timeframe-context.ts';
import { exchangeName } from '../ui/exchange.mjs';

// A fractal first becomes observable when the right non-containing bar closes.
// A later inclusion may extend that bar but must not postpone the first observation.
export function confirmedTurns(bars:Candle[]){
  const merged=mergeInclusions(bars);
  return merged.slice(1,-1).flatMap((mid,i)=>{
    const left=merged[i],right=merged[i+2];
    const top=mid.high>left.high && mid.high>right.high && mid.low>left.low && mid.low>right.low;
    const bottom=mid.high<left.high && mid.high<right.high && mid.low<left.low && mid.low<right.low;
    if(!top && !bottom)return [];
    return [{...(top?mid.highPoint:mid.lowPoint),top,confirmedAt:right.startIndex}];
  });
}

export function analyzeHistory(bars:Candle[]){
  const result=analyze(bars.map(bar=>({...bar,closed:true})),{penMode:'new',skipCalibration:true,skipTradePlans:true});
  return {macd:result.macd,strokes:result.strokes,segments:result.segments,centers:result.centers,
    strokeCenters:buildStrokeCenters(result.strokes),turns:confirmedTurns(bars)};
}

export function analyzeHourly(symbol: string, bars: Candle[], closedAtMs: number, interval:Interval='1h', months:Candle[]=[]) {
  const candles = bars.map(bar => ({ ...bar, closed: true }));
  const exchange = exchangeName({symbol});
  const data: MarketData = {
    instrument: { id: 'crypto:' + symbol, market: 'crypto', symbol, name: symbol, exchange, currency: 'USDT' },
    candles, interval, asOf: new Date(closedAtMs).toISOString(), source: exchange,
    adjustment: 'unadjusted', warnings: [], availableIntervals: [interval], delayNotice: '',
  };
  const context = { market: data.instrument.market, symbol, interval: data.interval, source: data.source, adjustment: data.adjustment };
  // A week can span two months. Never aggregate weekly ranges into a month.
  const complete = months.filter(c=>candleAvailableAt(c,'crypto','1M')*1000<=closedAtMs);
  const d=new Date(closedAtMs);
  const aligned=complete.length>=35 && complete.every((c,i)=>
    c.time*1000===Date.UTC(d.getUTCFullYear(),d.getUTCMonth()+i-complete.length,1));
  const higher:MarketData|null = interval==='1w'
    ? (aligned?{...data,interval:'1M',availableIntervals:['1M'],candles:complete.map(c=>({...c,closed:true}))}:null)
    : deriveHigherFromPrimary(data);
  const parent=higherInterval('crypto',interval);
  const analysis = analyze(candles, {
    penMode: 'new', skipCalibration: true, skipTradePlans: true,
    context: { ...context, higher: higher ? { interval: higher.interval, status: 'ready', data: higher } :
      parent ? { interval: parent, status: 'error' } : undefined },
  });
  const forecast = buildForecast(candles, analysis, { ...context, asOf: closedAtMs / 1000 });
  return { symbol, closedAtMs, count: candles.length, higherCount: higher?.candles.length ?? 0,
    macd: analysis.macd, strokes: analysis.strokes, segments: analysis.segments, centers: analysis.centers,
    strokeCenters:buildStrokeCenters(analysis.strokes),turns:confirmedTurns(candles),
    signals: analysis.signals, fractals: analysis.fractals,
    higherDirection: analysis.confluence?.higher.status === 'ready' ? analysis.confluence.higher.direction : null,
    interval, parent,
    higherCloseMs: higher ? candleAvailableAt(higher.candles.at(-1)!,'crypto',higher.interval)*1000 : null, forecast };
}
