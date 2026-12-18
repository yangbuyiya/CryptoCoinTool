import {plan,keyOf,dueAt,delay} from './demand.mjs';
import {createStream} from './stream.mjs';
import {nextFunding} from './stats.mjs';

const boundary=t=>Math.floor(t/300000)*300000;
const message=e=>String(e?.message||e);
export function createFeed({invoke,listen,changed,clock=Date.now,timers=globalThis}){
  let session,offset=0,revision=0,interval,debounce,modelTimer,retryTimer;
  let jobs=new Map(),model,active=0;
  const now=()=>clock()+offset;
  const fetchSeries=args=>invoke('derivatives_request',args);
  const runModel=args=>invoke('heatmap_calculate',args);
  const end=()=>session?.cutoff??now();
  const stream=createStream({invoke,listen,changed,now});
  const get=(kind,period)=>jobs.get(keyOf(kind,period));
  const read=(kind,period)=>get(kind,period)?.rows||[];
  function cancel(){
    timers.clearTimeout(retryTimer);
    if(active)invoke('derivatives_cancel',{session:session.scope.session,revision}).catch(()=>{});
    revision++;active=0;
    for(const job of jobs.values())job.pending=false;
  }
  function clearModel(){
    timers.clearTimeout(modelTimer);
    if(model)invoke('heatmap_clear').catch(()=>{});
    model=null;
  }
  function stop(){
    if(!session)return;
    timers.clearTimeout(debounce);timers.clearInterval(interval);
    stream.stop(true);cancel();clearModel();
    jobs.clear();session=null;
  }
  function calculate(){
    const current=model;
    if(!current)return;
    const oi=get('oiHistory','5m'),marks=get('marks','5m');
    if(!oi?.rows||!marks?.rows||oi.until!==marks.until)return;
    if(current.oi===oi.rows&&current.marks===marks.rows)return;
    timers.clearTimeout(modelTimer);
    const {params}=current,cutoff=marks.until;
    const token=model={params,oi:oi.rows,marks:marks.rows,result:current.result};
    modelTimer=timers.setTimeout(async()=>{
      if(model!==token)return;
      try{
        token.result=await runModel({params,oi:token.oi,marks:token.marks,cutoff});
      }catch(error){token.error=message(error);}
      if(model===token)changed('heatmap');
    },100);
  }
  async function request(job){
    const token=revision,at=end(),{kind,period,count}=job.query;
    const until=period==='5m'?boundary(at):at;
    const args={...session.scope,revision,...job.query};
    if(period||session.cutoff)args.beforeMs=until;
    job.pending=true;active++;
    try{
      const rows=await fetchSeries(args);
      if(revision!==token)return;
      if(!Array.isArray(rows)||!rows.length)throw Error('无可用的公开样本');
      job.rows=rows.slice(-count);
      job.until=until;job.error='';job.attempt=0;
      job.due=dueAt(job.query,at,session.cutoff);
      if(kind==='funding'||kind==='fundingHistory')scheduleSettlement(at,kind);
      calculate();
    }catch(error){
      if(revision!==token)return;
      job.error=message(error);job.due=now()+delay(job.attempt++,error);
      job.blockedUntil=now()+(Number(error?.retryAfterMs)||0);
    }finally{
      if(revision===token){
        active--;job.pending=false;changed(kind);pump();
      }
    }
  }
  function scheduleSettlement(at,kind){
    if(session.cutoff)return;
    const job=get('fundingHistory'),forecast=read('funding').at(-1);
    if(!job||!forecast)return;
    // Publication can lag the scheduled boundary. Keep the original target
    // separate from the retry clock until that actual settlement is observed.
    if(job.settlement<=at&&!(job.rows?.at(-1)?.ts>=job.settlement)){
      if(kind==='fundingHistory')job.due=at+60000;
      return;
    }
    job.settlement=nextFunding(forecast,at);
    if(!job.error)job.due=job.rows?job.settlement??Infinity:0;
  }
  function pump(){
    if(!session?.ready)return;
    const at=now();
    for(const job of jobs.values()){
      if(active>=2)break;
      if(job.pending)continue;
      if(job.due<=at)request(job);
    }
    if(session.cutoff){
      timers.clearTimeout(retryTimer);
      const wait=Math.min(...Array.from(jobs.values()).filter(j=>!j.pending&&j.due>at).map(j=>j.due-at));
      if(Number.isFinite(wait))retryTimer=timers.setTimeout(pump,wait);
    }
  }
  function begin(s){
    if(session!==s||!s.ready)return;
    if(!s.cutoff&&s.events)stream.start(s.scope);
    pump();
  }
  async function connect(s,subscription){
    const ok=await Promise.resolve(subscription).catch(()=>false);
    if(session!==s)return;
    if(ok===false){s.error='蜡烛会话不可用';changed('error');return;}
    if(s.cutoff)debounce=timers.setTimeout(()=>{s.ready=true;begin(s);},180);
    else{
      s.ready=true;
      begin(s);
      interval=timers.setInterval(()=>{
        if(session!==s)return;
        if(s.events)stream.book.trim(now());
        pump();changed('clock');
      },1000);
    }
  }
  function sync(view,cutoff,items){
    const {jobs:needs,events,model:params}=plan(items,!!cutoff);
    if(!['okxLast','okxMark'].includes(view.source)||!events&&!needs.size){stop();return;}
    const scope={session:view.session,owner:view.ownerSymbol,symbol:view.symbol};
    const id=JSON.stringify([scope,view.interval,view.source]);
    const fresh=id!==session?.id;
    if(fresh)stop();
    if(fresh||view.now!==session.observed)offset=view.now-clock();
    const reset=fresh||session.cutoff!==cutoff;
    if(reset){
      timers.clearTimeout(debounce);timers.clearInterval(interval);
      if(!fresh){stream.stop(false);cancel();clearModel();jobs.clear();}
      session={scope,id,cutoff,events,subscription:view.subscription};
    }
    session.observed=view.now;
    const obsolete=Array.from(jobs).filter(([k,j])=>needs.get(k)?.count!==j.query.count);
    if(obsolete.some(([,j])=>j.pending))cancel();
    for(const [key] of obsolete)jobs.delete(key);
    for(const [key,query] of needs)if(!jobs.has(key))jobs.set(key,{query,attempt:0,due:0});
    if(!params&&model)clearModel();
    if(params&&JSON.stringify(params)!==JSON.stringify(model?.params)){
      model={params};calculate();
    }
    if(!events&&session.events)stream.stop(true);
    session.events=events;
    if(reset||session.error&&view.subscription!==session.subscription){
      session.subscription=view.subscription;session.error='';connect(session,view.subscription);
    }else begin(session);
  }
  function retry(){
    if(!session)return;
    for(const job of jobs.values())if(job.error)job.due=job.blockedUntil||0;
    if(stream.error)stream.stop(false);
    if(model?.error){model={params:model.params};calculate();}
    begin(session);
  }
  function error(key,p){
    if(session?.error)return session.error;
    if(key==='events'||key==='distribution')return stream.error;
    const required=key==='heatmap'?[get('marks','5m'),get('oiHistory','5m'),model]:
      [get(key,key==='ratio'?p.period:undefined),get(key+'History',p.period)];
    return required.find(j=>j?.error)?.error;
  }
  return {sync,stop,read,stream,end,error,retry,get heat(){return model?.result;}};
}
