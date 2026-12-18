import {snapshots} from './trend-page.mjs';
import {createChartController,chartStatus,countdown} from './chart-controller.mjs';
import {createPlot} from './chart-plot.mjs';
import {alertDraft} from './trend-view.mjs';
import {intervals,shiftTime} from './interval.mjs';
import {spotSource} from './exchange.mjs';
import {prefs as chartPrefs} from './chart/derivatives/preferences.mjs';
import {allowedLayers,createMarketStores,layerAvailability,marketPicker,updateMarketPicker} from './chart/market.mjs';

const panel=document.querySelector('#chart-content');
const native=window.__TAURI__;
const windowVisible=async()=>!(await native.window.getCurrentWindow().isMinimized());
let selected,minimized=false,revision=0;
const visible=()=>Boolean(selected && !panel.hidden && !document.hidden && !minimized &&
  panel.closest('dialog').hasAttribute('data-active'));
const css=document.createElement('link');
css.rel='stylesheet';css.href='chart.css';document.head.append(css);
const $=id=>document.getElementById('chart-'+id);
const market=marketPicker($('market-slot'));
const status=panel.querySelector('[role=status]'), retry=$('retry');
const plot=createPlot($('plot'),(tag,view)=>{
  if(!visible() || !tag.action || view.state!=='ready' || selected.symbol!==view.symbol)return;
  if(snapshots.exchangeNow(view.symbol)>=shiftTime(view.entry.closedAtMs,view.interval)){
    controller.retry();
    return;
  }
  const detail=alertDraft(view.symbol,tag.side,tag.id,tag.price,view.entry.closedAtMs,view.interval);
  window.dispatchEvent(new CustomEvent('trend-set-alert',{detail}));
},visible);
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
  for(const [key,name] of Object.entries({strokes:'笔',segments:'线段',centers:'笔 / 线段中枢',plans:'方案价位',volume:'成交量',macd:'MACD',signals:'历史信号 · 分型',alerts:'监测中提醒'})){
    const row=document.createElement('label'),box=document.createElement('input');
    box.type='checkbox';box.name=key;box.checked=layers[key];
    box.onchange=()=>setLayer(key,box.checked);
    $(key)?.setAttribute('aria-pressed',String(layers[key]));
    row.append(box,name);menu.lastChild.append(row);
  }
  const row=document.createElement('label'),box=document.createElement('input');
  box.type='checkbox';box.name='hover';
  box.onchange=()=>chartPrefs.setHover(box.checked);
  row.append(box,'K 线悬浮卡');menu.lastChild.append(row);
  function syncHover(){
    box.checked=chartPrefs.hover;box.disabled=!chartPrefs.ready;
    row.title=chartPrefs.warning||'移动鼠标查看指针价与当根行情';
  }
  syncHover();chartPrefs.subscribe(syncHover);
});
document.addEventListener('pointerdown',e=>{if(!menu.contains(e.target))menu.open=false;});
const dialog=panel.closest('dialog');
let normal,restorePosition;
function focus(enabled){
  if(enabled)normal={symbol:selected.symbol,source:market.value,interval:$('interval').value,position:plot.position()};
  $('focus').textContent=enabled?'还原':'专注';
  window.tickViews.chartFocus(dialog,enabled);
  if(!enabled && normal){
    const snapshot=normal;normal=null;
    restorePosition=snapshot;
    $('interval').value=snapshot.interval;
    market.value=snapshot.source;
    if(selected.symbol!==snapshot.symbol && [...$('pair').options].some(o=>o.value===snapshot.symbol)){
      $('pair').value=snapshot.symbol;$('pair').dispatchEvent(new Event('change'));
    }else if(latest?.interval!==snapshot.interval||latest.source!==snapshot.source)sync();
    else {plot.restore(snapshot.position);restorePosition=null;}
  }
}
$('focus').onclick=()=>focus(!normal);
function dismissChartLayer(e){
  if(panel.hidden||!dialog.hasAttribute('data-active'))return;
  if(menu.open){
    e.preventDefault();menu.open=false;menu.firstChild.focus();
  }else if(plot.dismiss()){e.preventDefault();}
  else if(normal){e.preventDefault();focus(false);}
}
dialog.addEventListener('cancel',dismissChartLayer);
// A second consecutive dialog cancel may be non-cancelable in WebView2.
dialog.addEventListener('keydown',e=>{
  if(e.key==='Escape'&&!e.defaultPrevented)dismissChartLayer(e);
  if(e.code==='KeyH'&&!e.defaultPrevented&&!e.repeat&&!e.isComposing&&!e.ctrlKey&&!e.altKey&&!e.metaKey&&!e.shiftKey&&
    !e.target.matches('input,textarea,select')&&!e.target.isContentEditable&&visible()&&plot.inspectHover())e.preventDefault();
});
function clearFocus(){
  normal=restorePosition=null;dialog.removeAttribute('data-focus');$('focus').textContent='专注';
}
dialog.addEventListener('close',clearFocus);
window.addEventListener('tick-panel-change',()=>{if(panel.hidden)clearFocus();});
const direction=side=>({long:'偏多',short:'偏空',neutral:'方向待明'})[side]||'数据不足';
let latest;
let rulesEpoch=0;
async function refreshAlerts(){
  if(!visible()||market.value!=='spot')return;
  const id=++rulesEpoch,symbol=selected.symbol;
  const rows=await native.core.invoke('list_rules',{symbol});
  if(id===rulesEpoch && visible() && selected.symbol===symbol&&market.value==='spot')plot.rules(rows);
}
window.addEventListener('chart-rules-changed',refreshAlerts);
function redraw(){
  if (visible() && latest) plot.draw(latest,allowedLayers(layers,latest),true);
}
new ResizeObserver(redraw).observe($('plot'));
for(const key of ['volume','macd']){
  $(key).onclick=()=>setLayer(key,!layers[key]);
}
function render(view){
  const {quote,entry}=view, result=entry?.result;
  const spot=view.source==='spot',changed=latest?.session!==view.session;
  if(changed){
    const title=updateMarketPicker(market,view);
    $('source').textContent=spot?spotSource(view):title;
    layerAvailability(view,menu,$('volume'),layers);
  }
  $('price').textContent=quote?.price??'—';
  $('change').textContent=quote?.change?.replace('-','−')??(spot?'待报价':'—');
  $('change').dataset.tone=quote?.stale||!parseFloat(quote?.change)?'neutral':quote.negative?'down':'up';
  $('countdown').textContent=entry?countdown(view.now,view.interval):'—';
  status.textContent=chartStatus(view);
  status.parentElement.hidden=!status.textContent;
  retry.hidden=!['failed','stale'].includes(view.state);
  $('empty').hidden=Boolean(entry);
  $('empty').textContent=view.state==='failed'?'暂时无法显示 K 线':'正在获取行情…';
  $('close').textContent=entry?'收盘 '+new Date(entry.closedAtMs).toISOString().slice(0,16).replace('T',' ')+' UTC':'';
  $('direction').textContent=!spot?intervals[view.interval]+' · 永续合约':
    result?intervals[view.interval]+' '+direction(result.count>=35 && result.forecast.direction)+
    '　'+(result.parent?intervals[result.parent]+' '+direction(result.higherDirection):'无更大周期'):'';
  latest=view;
  plot.draw(view,allowedLayers(layers,view),changed);
  if(entry && restorePosition?.symbol===view.ownerSymbol && restorePosition.source===view.source && restorePosition.interval===view.interval){
    plot.restore(restorePosition.position);restorePosition=null;
  }
}

const controller=createChartController({
  store:createMarketStores({spot:snapshots,fetchHistory:args=>native.core.invoke('chart_history',args)}),
  visible,windowVisible,
  subscribe:args=>native.core.invoke('chart_subscription',args),
  render,
});
retry.onclick=controller.retry;
const events=Promise.all([
  preferences,
  native.event.listen('chart-kline',({payload})=>controller.receive(payload)),
  native.event.listen('trend-minimized',({payload})=>{minimized=payload;sync();}),
]);
function suspend(){
  controller.hide();plot.hide();
}
async function sync(){
  const id=++revision;
  if (!selected || panel.hidden || document.hidden || minimized) return suspend();
  await events;
  const allowed=await windowVisible();
  if (revision!==id) return;
  if (!allowed || !visible()) return suspend();
  controller.show(selected.symbol,$('interval').value,market.value);
  if(market.value!=='spot')return;
  refreshAlerts();
  const rows=await native.core.invoke('quote_snapshot');
  if (id===revision) controller.quote(rows);
}
document.addEventListener('visibilitychange',sync);
$('interval').onchange=market.onchange=()=>{
  if(!visible())return;
  restorePosition=undefined;
  revision++;
  controller.show(selected.symbol,$('interval').value,market.value);
  if(market.value==='spot')sync();
};
window.addEventListener('tick-quotes',e=>controller.quote(e.detail));
window.addEventListener('online',controller.retry);
export function open(pair){
  if(selected?.symbol!==pair.symbol&&selected)suspend();
  selected=pair;$('focus').disabled=false;return sync();
}
export function hide(){
  menu.open=false;$('focus').disabled=true;
  if(panel.hidden||!dialog.open)market.value='spot';
  selected=undefined;revision++;suspend();
}
