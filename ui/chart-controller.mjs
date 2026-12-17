import {floorTime,shiftTime} from './interval.mjs';
export function countdown(now,interval='1h') {
  const left=Math.ceil((shiftTime(floorTime(now,interval),interval)-now)/1000);
  return (left>=86400?Math.floor(left/86400)+'天 ':'')+
    [Math.floor(left/3600)%24,Math.floor(left/60)%60,left%60].map(v=>String(v).padStart(2,'0')).join(':');
}
export function chartStatus({state,entry,error,delayed,quote,bar}) {
  const notes = [];
  if (state === 'loading') notes.push('正在读取收盘数据…');
  if (state === 'failed') notes.push('读取失败 · ' + error);
  if (state === 'waiting') notes.push('等待收盘确认');
  if (state === 'stale') notes.push('收盘数据过期 · ' + error);
  if (entry?.result.gapBeforeMs) notes.push('历史有缺口，仅显示连续的 ' + entry.candles.length + ' 根');
  if (entry && entry.candles.length < 35) notes.push('样本不足');
  if (delayed) notes.push('盘中数据延迟' + (bar ? ' · ' + new Date(bar.eventMs).toISOString().slice(11,19) + ' UTC' : ''));
  if (quote?.stale) notes.push('实时报价已过期，暂停触发');
  return notes.join('　');
}

export function createChartController({store, visible, windowVisible, subscribe, render,
  now=Date.now, schedule=setTimeout, cancel=clearTimeout}) {
  let view, serial=0, timer;
  const current = v => v && view === v && visible();
  const paint = v => { if (current(v)) render({...v, now:store.exchangeNow(v.symbol)}); };
  function hide() {
    const old = view;
    view=undefined;
    cancel(timer);
    if (old) subscribe({session:old.session,symbol:null}).catch(()=>{});
  }
  function retryLater(v,message) {
    v.state = v.entry ? 'stale' : 'failed';
    v.error = message;
    v.retryAt = now() + v.backoff;
    v.backoff = Math.min(30000,2*v.backoff);
  }
  async function confirm(v) {
    if (!current(v) || v.busy || now()<v.retryAt) return;
    v.busy=true;
    v.state=v.entry?'waiting':'loading';
    paint(v);
    try {
      const allowed=await windowVisible();
      if (!current(v)) return;
      if (!allowed) return hide();
      const entry=await store.read(v.symbol,v.interval,()=>current(v),v.required);
      if (!current(v)) return;
      if (!entry) return hide();
      v.entry=entry;
      if (v.bar && v.bar.time*1000 < entry.closedAtMs) v.bar=undefined;
      if (entry.closedAtMs<v.required) {
        retryLater(v,'等待交易所发布');
      } else {
        v.state='ready'; v.backoff=1000; v.retryAt=0; v.error='';
      }
    } catch(error) {
      if (current(v)) retryLater(v,String(error.message||error));
    } finally { v.busy=false; paint(v); }
  }
  function demand(v,boundary) {
    v.required=Math.max(v.required,boundary);
    if (!v.entry || v.entry.closedAtMs<v.required) confirm(v);
  }
  function tick(v) {
    if (!current(v)) return;
    if (now()-v.lastStream>15000) v.delayed=true;
    if (v.entry) demand(v, floorTime(store.exchangeNow(v.symbol),v.interval));
    else confirm(v);
    paint(v);
    if (current(v)) timer=schedule(()=>tick(v),1000);
  }
  function receive({session,bar}) {
    const v=view;
    if (!current(v) || v.session!==session) return;
    if (!bar) { v.delayed=true; paint(v); return; }
    const start=bar.time*1000;
    if (start < (v.entry?.closedAtMs??0) || (v.bar && (bar.time<v.bar.time ||
        (bar.time===v.bar.time && (v.bar.closed || bar.eventMs<v.bar.eventMs || bar.volume<v.bar.volume))))) return;
    v.lastStream=now(); v.delayed=false;
    v.bar=bar;
    demand(v,bar.closed ? shiftTime(start,v.interval) : start);
    paint(v);
  }
  function show(symbol,interval='1h') {
    if (!visible()) return hide();
    if (view?.symbol===symbol && view.interval===interval) return;
    hide();
    const entry=store.peek(symbol,interval);
    const v=view={symbol,interval,session:++serial,entry,state:entry?'ready':'loading',
      required:0,lastStream:now(),backoff:1000,retryAt:0,delayed:false};
    subscribe({symbol,interval,session:v.session}).catch(()=>{if(current(v)){v.delayed=true;paint(v);}});
    tick(v);
  }
  function quote(rows) {
    if (!current(view)) return;
    view.quote=rows.find(row=>row.symbol===view.symbol);
    paint(view);
  }
  return {show,hide,receive,quote,retry(){
    if (current(view)) { view.retryAt=0; confirm(view); }
  }};
}
