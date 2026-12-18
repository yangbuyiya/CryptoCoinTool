import {floorTime,shiftTime} from './interval.mjs';
import {chartMarket} from './chart/market.mjs';
import {priceText} from './trend-view.mjs';
export function countdown(now,interval='1h') {
  const left=Math.ceil((shiftTime(floorTime(now,interval),interval)-now)/1000);
  return (left>=86400?Math.floor(left/86400)+'天 ':'')+
    [Math.floor(left/3600)%24,Math.floor(left/60)%60,left%60].map(v=>String(v).padStart(2,'0')).join(':');
}
export function chartStatus({state,entry,error,delayed,quote,bar,source='spot'}) {
  const notes = [];
  if (state === 'loading') notes.push('正在读取收盘数据…');
  if (state === 'failed') notes.push('读取失败 · ' + error);
  if (state === 'waiting') notes.push('等待收盘确认');
  if (state === 'stale') notes.push('收盘数据过期 · ' + error);
  if (entry?.result.gapBeforeMs) notes.push('历史有缺口，仅显示连续的 ' + entry.candles.length + ' 根');
  if (entry && entry.candles.length < 35) notes.push('样本不足');
  if (delayed) notes.push('盘中数据延迟' + (bar ? ' · ' + new Date(bar.eventMs).toISOString().slice(11,19) + ' UTC' : ''));
  if (quote?.stale) notes.push(source==='spot'?'实时报价已过期，暂停触发':'合约报价已过期');
  return notes.join('　');
}

export function createChartController({store, visible, windowVisible, subscribe, render,
  now=Date.now, schedule=setTimeout, cancel=clearTimeout}) {
  let view, serial=0, timer, snapshots;
  const current = v => v && view === v && visible();
  const paint = v => { if (current(v)) render({...v, now:snapshots.exchangeNow(v.symbol)}); };
  function hide() {
    const old = view;
    view=undefined;
    cancel(timer);
    if (old) {
      store.release?.(old);
      subscribe({session:old.session,symbol:null}).catch(()=>{});
    }
  }
  function retryLater(v,message) {
    v.state = v.entry ? 'stale' : 'failed';
    v.error = message;
    v.retryAt = now() + v.backoff;
    v.backoff = Math.min(30000,2*v.backoff);
  }
  function start(v){
    const {symbol,interval,session,ownerSymbol:owner}=v;
    v.subscription=subscribe({symbol,interval,owner,session}).then(()=>true,error=>{
      if(current(v)){v.streamError=String(error.message||error);delay(v);paint(v);}
      return false;
    });
  }
  async function confirm(v) {
    if (!current(v) || v.busy || now()<v.retryAt) return;
    v.busy=true;
    v.state=v.entry?'waiting':'loading';
    paint(v);
    try {
      if(v.source!=='spot'){
        if(!v.subscription)start(v);
        if(!await v.subscription){v.subscription=null;throw Error(v.streamError);}
        if(!current(v))return;
      }
      const allowed=await windowVisible();
      if (!current(v)) return;
      if (!allowed) return hide();
      const entry=await snapshots.read(v.symbol,v.interval,()=>current(v),v.required);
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
    if (now()-v.lastStream>15000) delay(v);
    if (v.entry) demand(v, floorTime(snapshots.exchangeNow(v.symbol),v.interval));
    else confirm(v);
    paint(v);
    if (current(v)) timer=schedule(()=>tick(v),1000);
  }
  function delay(v){
    v.delayed=true;
    if(v.source!=='spot'&&v.quote&&!v.quote.stale)v.quote={...v.quote,stale:true};
  }
  function receive({session,bar}) {
    const v=view;
    if (!current(v) || v.session!==session) return;
    if (!bar) { delay(v); paint(v); return; }
    const start=bar.time*1000;
    if (start < (v.entry?.closedAtMs??0) || (v.bar && (bar.time<v.bar.time ||
        (bar.time===v.bar.time && (v.bar.closed || bar.eventMs<v.bar.eventMs || bar.volume<v.bar.volume))))) return;
    if(v.source!=='spot'){
      if(!Number.isFinite(bar.close)||bar.close<=0||
        (v.hasVolume?(!Number.isFinite(bar.volume)||bar.volume<0):bar.volume!==null))return;
      v.quote={symbol:v.symbol,price:priceText(bar.close),stale:false};
    }
    v.lastStream=now(); v.delayed=false;
    v.bar=bar;
    demand(v,bar.closed ? shiftTime(start,v.interval) : start);
    paint(v);
  }
  function show(ownerSymbol,interval='1h',source='spot') {
    if (!visible()) return hide();
    if (view?.ownerSymbol===ownerSymbol && view.interval===interval && view.source===source) return;
    hide();
    const market=chartMarket(ownerSymbol,source),{symbol}=market,session=++serial;
    snapshots=store.forChart?.({...market,interval,session})??store;
    const entry=snapshots.peek(symbol,interval);
    const v=view={...market,interval,session,entry,state:entry?'ready':'loading',
      required:0,lastStream:now(),backoff:1000,retryAt:0,delayed:false};
    start(v);
    tick(v);
  }
  function quote(rows) {
    if (!current(view)||view.source!=='spot') return;
    view.quote=rows.find(row=>row.symbol===view.symbol);
    paint(view);
  }
  return {show,hide,receive,quote,retry(){
    if (current(view)) { view.retryAt=0; confirm(view); }
  }};
}
