import {eventBook} from './events.mjs';

export function createStream({invoke,listen,changed,now}){
  let book=eventBook(),target,unlisten,revision=0,state='',error='';
  const send=(id,active)=>invoke('derivatives_stream',{...id,active});
  function stop(clear=false){
    const old=target;target=null;
    if(old){
      if(!clear)book.push({state:'offline'},now());
      unlisten?.();unlisten=null;
      send(old,false).catch(()=>{});
    }
    if(clear)book=eventBook();
    state=error='';
  }
  async function start(scope){
    if(target)return;
    const id=target={...scope,revision:++revision};
    state='connecting';error='';
    try{
      const off=await listen('derivatives-liquidations',({payload:p})=>{
        if(target!==id||!p||Object.keys(id).some(k=>p[k]!==id[k]))return;
        state=p.state;error='';
        book.push(p,now());changed('events');
      });
      if(target!==id){off();return;}
      unlisten=off;
      await send(id,true);
    }catch(e){
      if(target!==id)return;
      state='offline';error=String(e?.message||e);
      unlisten?.();unlisten=null;changed('events');
    }
  }
  return {start,stop,get error(){return error;},get state(){return state;},get book(){return book;}};
}
