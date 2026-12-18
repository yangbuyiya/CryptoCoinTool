import {floorTime,shiftTime} from '../interval.mjs';

const DAY=86_400_000;
const invoke=(name,args)=>window.__TAURI__.core.invoke(name,args);
// One bounded prefix and daily range per subscription. A new owner, source,
// interval or resumed window always gets a fresh subscription promise.
const prefixes=new WeakMap(),days=new WeakMap();
function liveSession(view,earliest){
  return view.entry?.candles?.[0]?.time===earliest&&!view.entry.result?.gapBeforeMs?view.subscription:null;
}

export async function historyPage(view,interval,beforeMs,call=invoke){
  const args={symbol:view.symbol,interval,beforeMs};
  if(!view.source||view.source==='spot')return call('hourly_history',args);
  if(view.subscription&&!await view.subscription)throw Error('看板订阅未建立');
  return call('chart_history',{...args,owner:view.ownerSymbol,session:view.session});
}

// Never merge this auxiliary history into the online snapshot or the scroll buffer.
async function range(view,interval,start,end,active,call){
  let cursor=end;
  const result=[];
  // At most 2400 displayed daily bars plus one complete previous day, or
  // 1439 missing minutes. Guard against short or non-advancing API responses.
  for(let i=0;i<4&&cursor>start&&active();i++){
    const page=await historyPage(view,interval,cursor,call);
    if(!active())return [];
    if(page.symbol!==view.symbol||page.closedAtMs!==cursor)throw Error('补取行情来源或时间不匹配');
    const rows=page.candles;
    if(!rows.length)break;
    if(rows.some((b,j)=>b.time*1000!==shiftTime(cursor,interval,j-rows.length)))throw Error('补取数据不连续');
    result.unshift(...rows.filter(b=>b.time*1000>=start));
    cursor=rows[0].time*1000;
    if(page.gapBeforeMs)break;
  }
  return result;
}

export async function loadPrefix(view,earliest,active=()=>true,call=invoke){
  if(view.hasVolume===false||['1d','1w','1M'].includes(view.interval))return [];
  const end=earliest*1000,start=floorTime(end,'1d'),session=liveSession(view,earliest);
  const old=prefixes.get(session);
  const rows=old?.start===start&&old.end===end?old.rows:
    await range(view,view.interval,start,end,active,call);
  // Carry the oldest confirmed bar across the next 800-bar rollover.
  if(session&&active()&&(start===end||rows[0]?.time*1000===start)){
    prefixes.set(session,{start,end:shiftTime(end,view.interval),rows:[...rows,view.entry.candles[0]]});
  }
  return rows;
}

export async function loadDaily(view,earliest,active=()=>true,call=invoke){
  if(['1w','1M'].includes(view.interval))return [];
  const first=earliest*1000;
  const start=floorTime(first,'1d')-DAY;
  const end=floorTime(Math.min(view.entry.closedAtMs,shiftTime(first,view.interval,2400)),'1d');
  const session=liveSession(view,earliest),old=days.get(session);
  if(old?.end===end&&old.start<=start)return old.rows.filter(b=>b.time*1000>=start);
  const rows=await range(view,'1d',start,end,active,call);
  if(session&&active()&&rows[0]?.time*1000===start)days.set(session,{start,end,rows});
  return rows;
}
