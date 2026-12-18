import {createSnapshotStore} from '../trend-controller.mjs';
import {exchangeName} from '../exchange.mjs';

export function chartMarket(ownerSymbol,source='spot'){
  if(source==='spot')return {symbol:ownerSymbol,ownerSymbol,source,hasVolume:true};
  const prefix=source==='okxMark'?'mark':source==='okxLast'?'last':null;
  const base=ownerSymbol.replace(/-?USDT$/,'');
  if(!prefix||!base||base===ownerSymbol)throw Error('无效的永续图表来源');
  return {symbol:'okx:'+prefix+':'+base+'-USDT-SWAP',ownerSymbol,source,hasVolume:source!=='okxMark'};
}

export function marketPicker(slot){
  const select=document.createElement('select');
  select.id='chart-market';
  select.setAttribute('aria-label','K 线市场及价格依据');
  select.append(new Option('现货','spot'),new Option('OKX 永续 · 标记价','okxMark'),new Option('OKX 永续 · 最新价','okxLast'));
  slot.append(select);
  return select;
}

export function marketTitle(view) {
  if(view.source==='spot')return exchangeName(view)+' 现货 · '+view.symbol;
  return 'OKX '+view.symbol.split(':').at(-1)+' · '+(view.hasVolume?'合约最新价':'标记价 · 无成交量');
}

export function updateMarketPicker(select,view){
  const title=marketTitle(view);
  const spot=chartMarket(view.ownerSymbol),instrument=chartMarket(view.ownerSymbol,'okxLast').symbol.split(':').at(-1);
  select.options[0].textContent=marketTitle(spot);
  select.options[1].textContent='OKX '+instrument+' · 标记价';
  select.options[2].textContent='OKX '+instrument+' · 最新价';
  select.title=title;
  return title;
}

// The existing trend snapshot store and its eight spot slots are untouched.
// A separate bounded LRU binds every pending request to its captured owner.
export function createMarketStores({spot,fetchHistory,now=Date.now}){
  const cache=new Map();
  function forChart(view){
    if(view.source==='spot')return spot;
    const {symbol,interval,ownerSymbol:owner}=view;
    const key=[owner,symbol,interval].join('/');
    let item=cache.get(key);
    if(item)cache.delete(key);
    else {
      item={};
      item.store=createSnapshotStore({now,
        fetchHistory:(symbol,afterCloseMs,interval)=>fetchHistory({owner,symbol,interval,afterCloseMs,session:item.session}),
        // The spot engine requires volume. Perpetuals get the same MACD
        // from the chart calculator, which accepts a price-only series.
        calculate:()=>({macd:[]})
      });
    }
    item.session=view.session;
    cache.set(key,item);
    if(cache.size>8)cache.delete(cache.keys().next().value);
    return item.store;
  }
  function release(view){
    // Never attach a new session to work whose last consumer was hidden.
    if(view.busy&&view.source!=='spot')cache.delete([view.ownerSymbol,view.symbol,view.interval].join('/'));
  }
  return {forChart,release};
}

export function allowedLayers(layers,view){
  if(view.source==='spot')return layers;
  return {...layers,volume:layers.volume&&view.hasVolume,strokes:false,segments:false,centers:false,
    plans:false,signals:false,alerts:false};
}

export function layerAvailability(view,menu,volume,layers){
  const spot=view.source==='spot';
  for(const input of menu.querySelectorAll('input')){
    if(input.name==='hover')continue;
    const reason=input.name==='volume'&&!view.hasVolume?'标记价没有成交量':
      !spot&&!['volume','macd'].includes(input.name)?'仅在现货看板显示':'';
    input.disabled=Boolean(reason);
    input.checked=!reason&&layers[input.name];
    input.parentElement.title=reason;
  }
  volume.disabled=!view.hasVolume;
  volume.textContent=view.hasVolume?(spot?'成交量':'成交量(张)'):'无成交量';
  volume.setAttribute('aria-pressed',String(layers.volume&&view.hasVolume));
}
