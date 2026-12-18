import {restore,rangeOf,validate,unavailable,enabled} from './registry.mjs';
import {element,button,fileStore} from '../controls.mjs';
import {contractPanel} from '../derivatives/panel.mjs';

export function indicatorPanel({popup,guide,invoke,redraw,retry}){
  const trigger=document.querySelector('#chart-indicators');
  const pane=element('select');pane.id='chart-pane';pane.hidden=true;
  pane.setAttribute('aria-label','切换指标副图');trigger.after(pane);
  const msg=element('div',null,'chart-error');
  let raw={},items=restore(),selected,ready=false,view,layers={},status=new Map(),warning='';
  function report(message){
    warning=message;msg.replaceChildren(message);
    trigger.title=message||'组合主图、撑压线和副图';
    trigger.classList.toggle('unsaved',!!message);
    if(message)msg.append(button('重试',()=>ready?store.save(raw):load()));
  }
  const store=fileStore('indicators',invoke,report);
  async function load(){
    try{
      raw=await store.read();items=restore(raw);selected=raw.pane;
      report('');ready=true;redraw();
      if(popup.shown(trigger))show();
    }catch(e){report(String(e.message||e));}
  }
  function save(item){
    if(item){
      const {spec,params,on}=item;
      raw[spec.key]={params,on,version:spec.version};
      item.warning='';
      if(spec.pane&&on)selected=spec.key;
    }
    raw.pane=selected;store.save(raw);redraw();
  }
  pane.onchange=()=>{selected=pane.value;save();};
  const controls=new Map();
  function sync(context,active){
    ({view,layers}=context);
    status=new Map(active.map(row=>[row.key,row]));
    const keys=active.filter(row=>row.item.spec.pane).map(row=>row.key);
    if(pane.dataset.keys!==keys.join(',')){
      pane.replaceChildren(...keys.map(key=>new Option(items.get(key).spec.name,key)));
      pane.dataset.keys=keys.join(',');pane.hidden=keys.length<2;
    }
    pane.value=keys.includes(selected)?selected:keys[0]||'';
    trigger.textContent='指标'+(active.length?' · '+active.length:'');
    if(popup.shown(trigger))refresh();
    return pane.value;
  }
  function refresh(){
    for(const [key,{check,label,reload,focus}] of controls){
      const item=items.get(key),row=status.get(key);
      check.checked=!!enabled(item,layers);
      const denied=unavailable(item.spec,view);
      check.disabled=!!denied&&!check.checked;
      label.textContent=denied||item.warning||row?.error||row?.output?.reason||item.spec.note;
      label.classList.toggle('invalid',!!(denied||item.warning||row?.error));
      reload.hidden=!row?.error||!!denied;
      focus.hidden=!item.spec.pane||!item.on||key===pane.value;
    }
  }
  function row(item){
    const {spec}=item,{key}=spec;
    const box=element('article'),line=element('div'),title=element('label'),check=element('input');
    check.type='checkbox';check.dataset.indicator=key;
    title.append(check,spec.name);
    const label=element('small'),fields=element('div',null,'indicator-params'),error=element('small',null,'invalid');
    const update=()=>{
      fields.replaceChildren();
      for(const k of Object.keys(spec.params)){
        const [name,min,max,step]=rangeOf(k),field=element('label',name),input=element('input');
        Object.assign(input,{type:'number',value:item.params[k],min,max,step:step||1,name:k});
        input.setAttribute('aria-label',spec.name+' '+name);
        input.onchange=()=>{
          const params={...item.params,[k]:input.valueAsNumber};
          error.textContent=validate(spec,params)||'';
          if(error.textContent){input.value=item.params[k];return;}
          item.params=params;save(item);
        };
        field.append(input);fields.append(field);
      }
    };
    check.onchange=()=>{
      if(spec.legacy){
        const legacy=document.querySelector('#chart-layers input[name='+key+']');
        if(legacy.checked!==check.checked)legacy.click();
      }else {item.on=check.checked;save(item);}
    };
    const reset=button('重置',()=>{item.params={...spec.params};error.textContent='';update();save(item);});
    reset.hidden=!Object.keys(spec.params).length;
    const reload=button('重试',()=>retry(key)),focus=button('显示此副图',()=>{selected=key;save();});
    controls.set(key,{check,label,reload,focus});
    line.append(title);
    const help=guide.helpButton(spec);
    if(help)line.append(help);
    line.append(focus,reload,reset);update();box.dataset.indicatorRow=key;
    box.append(line,label,fields,error);return box;
  }
  let tab='撑压线',content,disposeContract;
  function show(){
    disposeContract?.();disposeContract=null;
    controls.clear();content.replaceChildren(msg);content.scrollTop=0;
    const tabs=element('nav');content.append(tabs);
    for(const group of ['撑压线','主图','副图','量能','合约']){
      const b=button(group,()=>{tab=group;show();content.querySelector('[aria-pressed=true]')?.focus();});
      b.setAttribute('aria-pressed',String(group===tab));tabs.append(b);
    }
    if(tab==='合约'){msg.remove();disposeContract=contractPanel(content,guide,view);return;}
    if(!ready){if(!warning)msg.textContent='读取参数中…';return;}
    for(const item of items.values())if(item.spec.group===tab)content.append(row(item));
    refresh();
  }
  trigger.onclick=()=>popup.open(trigger,'技术指标',panel=>{
    content=element('div',null,'indicator-panel');panel.append(content);show();
    return ()=>{disposeContract?.();disposeContract=null;controls.clear();msg.remove();content=null;};
  });
  load();
  return {sync,get items(){return items;}};
}
