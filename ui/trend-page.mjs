import { renderTrend } from './trend-view.mjs';
import { createSnapshotStore, createTrendController } from './trend-controller.mjs';

const panel = document.querySelector('#trend-content');
const native = window.__TAURI__;
const currentWindow = native.window.getCurrentWindow();
const windowVisible = async () => !(await currentWindow.isMinimized());
let minimized = false, selected, initialized = false;
export const snapshots = createSnapshotStore({
  fetchHistory: (symbol, afterCloseMs, interval) => native.core.invoke('hourly_history', {symbol, afterCloseMs,interval}),
  calculate: async (symbol, bars, closedAtMs, active,interval) => {
    const {analyzeHourly} = await import('./generated/trend-engine.mjs');
    if (await windowVisible() && active()) return analyzeHourly(symbol, bars, closedAtMs,interval);
  },
});
const controller = createTrendController({
  store: snapshots,
  visible: () => Boolean(selected && !document.hidden && !minimized &&
    !panel.hidden && panel.closest('dialog').hasAttribute('data-active')),
  windowVisible,
  render: state => renderTrend(panel, state, controller.retry, draft =>
    window.dispatchEvent(new CustomEvent('trend-set-alert', {detail: draft}))),
});
function sync() {
  if (initialized && selected && !document.hidden && !minimized) controller.show(selected.symbol);
  else controller.hide();
}
let revision = 0;
const initializedWindow = native.event.listen('trend-minimized', ({payload}) => {
  revision++; minimized = payload; sync();
}).then(async () => {
  const id = revision;
  const state = await currentWindow.isMinimized();
  if (id === revision) minimized = state;
  initialized = true;
});
document.addEventListener('visibilitychange', sync);
window.addEventListener('online', () => controller.retry());
export function hide() { selected = undefined; controller.hide(); }
export async function open(pair) {
  selected = pair;
  try { await initializedWindow; sync(); }
  catch (error) { if (selected === pair) renderTrend(panel, {state:'failed',message:String(error)}, () => open(pair)); }
}
