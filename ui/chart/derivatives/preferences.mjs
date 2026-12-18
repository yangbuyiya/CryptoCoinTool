import {defaults,toolIds,validate} from './settings.mjs';
import {fileStore} from '../controls.mjs';

export function createPreferences(invoke){
  const listeners=new Set(),invalid=new Set();
  let raw={},ready=false,warning='',queue=Promise.resolve();
  const changed=key=>{for(const fn of listeners)fn(key);};
  const store=fileStore('derivatives',invoke,message=>{
    if(message!==warning){warning=message;changed('warning');}
  });
  const items={};
  function restore(){
    invalid.clear();
    for(const id of toolIds){
      const saved=raw[id];
      const valid=saved?.version===1&&typeof saved.on==='boolean'&&!validate(id,saved.params);
      if(!valid&&saved!==undefined)invalid.add(id);
      items[id]=valid?{on:saved.on,params:saved.params}:{on:false,params:defaults(id)};
    }
  }
  restore();
  async function load(){
    try{
      raw=await store.read();restore();ready=true;warning='';
    }catch(error){warning=String(error.message||error);}
    changed('load');
  }
  function save(key){
    queue=store.save(raw);changed(key);
  }
  function set(id,on,params){
    if(!ready)return warning||'正在读取偏好';
    const error=validate(id,params);
    if(error)return error;
    const data={on:on===true,params:structuredClone(params)};
    items[id]=data;invalid.delete(id);raw[id]={version:1,...data};save(id);
  }
  return {load,items,invalid,set,
    reset:id=>set(id,items[id].on,defaults(id)),
    get ready(){return ready;},get warning(){return warning;},
    get hover(){return raw.hover!==false;},
    setHover(on){if(ready){raw.hover=!!on;save('hover');}},
    subscribe(fn){listeners.add(fn);return ()=>listeners.delete(fn);},
    retry:()=>ready?(queue=store.save(raw)):load(),saved:()=>queue};
}

export const prefs=createPreferences((cmd,args)=>window.__TAURI__.core.invoke(cmd,args));
if(globalThis.window?.__TAURI__)prefs.load();
