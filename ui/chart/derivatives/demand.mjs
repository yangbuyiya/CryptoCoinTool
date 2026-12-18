import {periodMs} from './stats.mjs';
export const keyOf=(kind,period)=>kind+':'+(period||'');
export function plan(items,history){
  const jobs=new Map();
  function need(kind,period,count=1){
    const key=keyOf(kind,period);
    if(!jobs.has(key)||jobs.get(key).count<count)jobs.set(key,{kind,period,count});
  }
  const {events,distribution,oi,ratio,funding,heatmap}=items;
  if(oi.on){
    if(!history)need('oi');
    need('oiHistory',oi.params.period,100);
  }
  if(ratio.on)need('ratio',ratio.params.period,100);
  if(funding.on){
    if(!history)need('funding');
    need('fundingHistory',undefined,funding.params.count);
  }
  let model;
  if(heatmap.on){
    const {hours,leverage,mmr,halfLife,step}=heatmap.params;
    model={hours,leverage,mmr,halfLife,step};
    const count=hours*24+1; // include the preceding warm-up window and its baseline
    need('oiHistory','5m',count);
    need('marks','5m',count);
  }
  return {jobs,model,events:events.on||distribution.on};
}
export function dueAt({kind,period},now,history){
  if(history)return Infinity;
  if(period)return (Math.floor(now/periodMs[period])+1)*periodMs[period]+1500;
  return kind==='fundingHistory'?Infinity:now+(kind==='oi'?15000:60000);
}
export function delay(attempt,error){
  return Math.max(Number(error?.retryAfterMs)||0,
    Math.min(60000,2000*2**Math.min(5,attempt)+Math.random()*400));
}
