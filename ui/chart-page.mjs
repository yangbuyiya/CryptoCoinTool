import {snapshots} from './trend-page.mjs';
import {createChartController,chartStatus,countdown} from './chart-controller.mjs';
import {createPlot} from './chart-plot.mjs';
import {alertDraft} from './trend-view.mjs';
import {intervals,shiftTime} from './interval.mjs';

const panel=document.querySelector('#chart-content');
const native=window.__TAURI__;
const windowVisible=async()=>!(await native.window.getCurrentWindow().isMinimized());
let selected,minimized=false,revision=0;
const visible=()=>Boolean(selected && !panel.hidden && !document.hidden && !minimized &&
  panel.closest('dialog').hasAttribute('data-active'));
const css=document.createElement('link');
css.rel='stylesheet';css.href='chart.css';document.head.append(css);
const $=id=>document.getElementById('chart-'+id);
const status=panel.querySelector('[role=status]'), retry=$('retry');
const plot=createPlot($('plot'),(tag,view)=>{
  if(!visible() || !tag.action || view.state!=='ready' || selected.symbol!==view.symbol)return;
  if(snapshots.exchangeNow()>=shiftTime(view.entry.closedAtMs,view.interval)){
    controller.retry();
    return;
  }
  const detail=alertDraft(view.symbol,tag.side,tag.id,tag.price,view.entry.closedAtMs,view.interval);
  window.dispatchEvent(new CustomEvent('trend-set-alert',{detail}));
});
const layers={};
const menu=document.createElement('details');
menu.id='chart-layers';
menu.innerHTML='<summary>图层</summary><div></div>';
$('minimize').before(menu);
let saving=Promise.resolve();
function setLayer(key,value){
  layers[key]=value;
  menu.querySelector('input[name='+key+']').checked=value;
  $(key)?.setAttribute('aria-pressed',String(value));
  redraw();
  const prefs={...layers};
  saving=saving.then(()=>native.core.invoke('chart_layers',{prefs})).catch(error=>{
    status.textContent=String(error);status.parentElement.hidden=false;
  });
}
const preferences=native.core.invoke('chart_layers').then(prefs=>{
  Object.assign(layers,prefs);
  for(const [key,name] of Object.entries({strokes:'笔',segments:'线段',centers:'笔 / 线段中枢',plans:'方案价位',volume:'成交量',macd:'MACD'})){
    const row=document.createElement('label'),box=document.createElement('input');
    box.type='checkbox';box.name=key;box.checked=layers[key];
    box.onchange=()=>setLayer(key,box.checked);
    $(key)?.setAttribute('aria-pressed',String(layers[key]));
    row.append(box,name);menu.lastChild.append(row);
  }
});
document.addEventListener('pointerdown',e=>{if(!menu.contains(e.target))menu.open=false;});
document.addEventListener('keydown',e=>{
  if(e.key==='Escape' && menu.open){
    e.preventDefault();e.stopImmediatePropagation();menu.open=false;menu.firstChild.focus();
  }
},true);
const direction=side=>({long:'偏多',short:'偏空',neutral:'方向待明'})[side]||'数据不足';
let latest;
function redraw(){
  if (visible() && latest) plot.draw(latest,layers,true);
}
new ResizeObserver(redraw).observe($('plot'));
for(const key of ['volume','macd']){
  $(key).onclick=()=>setLayer(key,!layers[key]);
}
function render(view){
  const {quote,entry}=view, result=entry?.result;
  $('price').textContent=quote?.price??'—';
  $('change').textContent=quote?.change?.replace('-','−')??'待报价';
  $('change').dataset.tone=quote?.stale||!parseFloat(quote?.change)?'neutral':quote.negative?'down':'up';
  $('countdown').textContent=entry?countdown(view.now,view.interval):'—';
  status.textContent=chartStatus(view);
  status.parentElement.hidden=!status.textContent;
  retry.hidden=!['failed','stale'].includes(view.state);
  $('empty').hidden=Boolean(entry);
  $('empty').textContent=view.state==='failed'?'暂时无法显示 K 线':'正在获取行情…';
  $('close').textContent=entry?'收盘 '+new Date(entry.closedAtMs).toISOString().slice(0,16).replace('T',' ')+' UTC':'';
  $('direction').textContent=result?intervals[view.interval]+' '+direction(result.count>=35 && result.forecast.direction)+
    '　'+(result.parent?intervals[result.parent]+' '+direction(result.higherDirection):'无更大周期'):'';
  latest=view;
  plot.draw(view,layers);
}

const controller=createChartController({
  store:snapshots, visible, windowVisible,
  subscribe:args=>native.core.invoke('chart_subscription',args),
  render,
});
retry.onclick=controller.retry;
const events=Promise.all([
  preferences,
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
  controller.show(selected.symbol,$('interval').value);
  const rows=await native.core.invoke('quote_snapshot');
  if (id===revision) controller.quote(rows);
}
document.addEventListener('visibilitychange',sync);
$('interval').onchange=()=>{controller.hide();sync();};
window.addEventListener('tick-quotes',e=>controller.quote(e.detail));
window.addEventListener('online',controller.retry);
export function open(pair){selected=pair;return sync();}
export function hide(){menu.open=false;selected=undefined;revision++;controller.hide();}
