import { renderTrend } from './trend-view.mjs';

const panel = document.querySelector('#trend-content');
let generation = 0;
export function hide() { generation++; }
export async function open(pair) {
  const id = ++generation;
  renderTrend(panel, {state:'loading'});
  try {
    const data = await window.__TAURI__.core.invoke('hourly_history', {symbol:pair.symbol});
    if (id !== generation) return;
    const {analyzeHourly} = await import('./generated/trend-engine.mjs');
    if (id !== generation) return;
    renderTrend(panel, {state:'ready', result:analyzeHourly(data.symbol, data.candles, data.closedAtMs)});
  } catch (error) {
    if (id === generation) renderTrend(panel, {state:'failed', message:String(error)}, () => open(pair));
  }
}
