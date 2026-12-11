import {snapshots} from './trend-page.mjs';
import {createChartController,chartStatus,countdown} from './chart-controller.mjs';

const panel=document.querySelector('#chart-content');
const native=window.__TAURI__;
const windowVisible=async()=>!(await native.window.getCurrentWindow().isMinimized());
let selected,minimized=false,revision=0;
const visible=()=>Boolean(selected && !panel.hidden && !document.hidden && !minimized &&
  panel.closest('dialog').hasAttribute('data-active'));
const status=document.createElement('span'), retry=document.createElement('button');
status.setAttribute('role','status');
retry.textContent='重试';
panel.replaceChildren(status,retry);

const controller=createChartController({
  store:snapshots, visible, windowVisible,
  subscribe:args=>native.core.invoke('chart_subscription',args),
  render(view) {
    status.textContent=[chartStatus(view),view.entry && '距收盘 '+countdown(view.now)].filter(Boolean).join(' · ');
    retry.hidden=!['failed','stale'].includes(view.state);
  },
});
retry.onclick=controller.retry;
const events=Promise.all([
  native.event.listen('chart-kline',({payload})=>controller.receive(payload)),
  native.event.listen('trend-minimized',({payload})=>{minimized=payload;sync();}),
]);
async function sync(){
  const id=++revision;
  if (!selected || panel.hidden || document.hidden || minimized) return controller.hide();
  await events;
  const allowed=await windowVisible();
  if (revision!==id) return;
  if (!allowed || !visible()) return controller.hide();
  controller.show(selected.symbol);
  const rows=await native.core.invoke('quote_snapshot');
  if (id===revision) controller.quote(rows);
}
document.addEventListener('visibilitychange',sync);
window.addEventListener('tick-quotes',e=>controller.quote(e.detail));
window.addEventListener('online',controller.retry);
export function open(pair){selected=pair;return sync();}
export function hide(){selected=undefined;revision++;controller.hide();}
