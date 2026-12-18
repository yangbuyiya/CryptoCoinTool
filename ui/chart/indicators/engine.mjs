import {enabled,unavailable,formula,isDefault} from './registry.mjs';

export function createEngine({invoke,loadDaily,loadPrefix,redraw}){
  const slots=new Map(),extras=new Map();
  let current,scheduled;
  function clear(){
    clearTimeout(scheduled);slots.clear();extras.clear();current=null;
  }
  function retry(key){
    slots.delete(key);
    extras.clear();
    redraw();
  }
  async function batch(kind,rows,ctx){
    const {view,history,bars}=ctx;
    const active=()=>current?.bars===bars&&rows.some(row=>slots.get(row.key)===row);
    try{
      let daily=[],prefix=[];
      if(kind){
        if(!extras.has(kind))extras.set(kind,(kind==='daily'?loadDaily:loadPrefix)(view,bars[0].time,active));
        const extra=await extras.get(kind);
        if(!active())return;
        if(kind==='daily')daily=extra;else prefix=extra;
      }
      const results=await invoke('chart_calculate',{
        series:view.symbol,interval:view.interval,volume:view.hasVolume!==false,
        bars:prefix.length?[...prefix,...bars]:bars,daily,history,visible:ctx.visible,
        requests:rows.map(r=>r.request)
      });
      if(!active())return;
      for(const row of rows){
        if(slots.get(row.key)!==row)continue;
        const out=results[row.key];
        if(!out||out.error||!out.series||Object.values(out.series).some(line=>!Array.isArray(line))){
          row.error=out?.error||'指标输出无效';continue;
        }
        if(prefix.length)for(const k of Object.keys(out.series))out.series[k]=out.series[k].slice(prefix.length);
        row.output=out;
      }
    }catch(e){
      if(!active())return;
      for(const row of rows)if(slots.get(row.key)===row)row.error=String(e.message||e);
    }
    if(active())redraw();
  }
  function flush(){
    const groups=new Map();
    for(const row of slots.values()){
      if(row.sent||row.error)continue;
      row.sent=true;
      if(!groups.has(row.kind))groups.set(row.kind,[]);
      groups.get(row.kind).push(row);
    }
    for(const [kind,rows] of groups)batch(kind,rows,current);
  }
  function sync({view,bars,span,history,layers,items}){
    const identity=[view.ownerSymbol,view.symbol,view.interval,view.session,history].join('|');
    if(current?.identity!==identity||current.bars!==bars)clear();
    if(!bars.length)return [];
    const visible=[span.start,Math.min(span.end,bars.length)];
    current={identity,view,bars,visible,history};
    const active=[];
    let changes=false;
    for(const item of items.values()){
      const {spec}=item,{id,key,version}=spec;
      if(!enabled(item,layers)||id==='volume'||(id==='macd'&&isDefault(item)&&(!view.source||view.source==='spot'))){
        if(slots.get(key)?.kind)extras.delete(slots.get(key).kind);
        slots.delete(key);continue;
      }
      const params=formula(item),signature=JSON.stringify([params,spec.viewport&&visible]);
      if(slots.get(key)?.signature!==signature){
        slots.set(key,{key,signature,item,request:{key,id,version,params},error:unavailable(spec,view),
          kind:spec.daily?'daily':spec.prefix?'prefix':''});
        changes=true;
      }
      active.push(slots.get(key));
    }
    if(changes){clearTimeout(scheduled);scheduled=setTimeout(flush,65);}
    return active;
  }
  return {sync,clear,retry};
}
