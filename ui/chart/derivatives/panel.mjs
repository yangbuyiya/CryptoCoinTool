import {button,element} from '../controls.mjs';
import {prefs} from './preferences.mjs';
import {tools,toolIds} from './settings.mjs';

function field(key,id,def,error){
  const caption=element('label',def.name);
  const {name,options,choices}=def;
  const current=()=>prefs.items[key].params[id];
  const commit=value=>{
    const item=prefs.items[key];
    error.textContent=prefs.set(key,item.on,{...item.params,[id]:value})||'';
    reset();
  };
  let reset;
  if(choices){
    const set=element('fieldset');
    set.append(element('legend',name));
    for(const n of choices){
      const option=element('label'),check=element('input');
      check.type='checkbox';check.name=id;check.value=n;
      check.onchange=()=>commit(choices.filter(v=>v===n?check.checked:current().includes(v)));
      option.append(check,n+'×');set.append(option);
    }
    reset=()=>set.querySelectorAll('input').forEach(el=>el.checked=current().includes(Number(el.value)));
    reset();return set;
  }
  const input=element(options?'select':'input');
  input.name=id;input.setAttribute('aria-label',tools[key].name+' '+name);
  if(options){
    options.forEach(v=>input.append(new Option(v,v)));
    input.onchange=()=>commit(options[input.selectedIndex]);
  }else if(typeof def.value==='boolean'){
    input.type='checkbox';input.onchange=()=>commit(input.checked);
  }else{
    Object.assign(input,{type:'number',min:def.min,max:def.max,step:def.step});
    input.onchange=()=>commit(input.valueAsNumber);
  }
  reset=()=>{if(input.type==='checkbox')input.checked=current();else input.value=current();};
  reset();caption.append(input);return caption;
}
export function contractPanel(content,guide,view){
  const warning=element('div',null,'chart-error');
  content.append(warning);
  const rows=[];
  for(const key of toolIds){
    const spec=tools[key],article=element('article',null,'contract-pref'),line=element('div');
    const label=element('label'),check=element('input'),note=element('small');
    const details=element('details'),fields=element('div',null,'contract-fields'),error=element('small',null,'invalid');
    article.dataset.contractRow=key;
    check.type='checkbox';check.dataset.contract=key;
    check.onchange=()=>{const item=prefs.items[key];prefs.set(key,check.checked,item.params);};
    label.append(check,spec.name);line.append(label);
    const help=guide.helpButton({key,id:key,name:spec.name});
    if(help)line.append(help);
    const update=()=>{
      error.textContent='';
      fields.replaceChildren(...Object.entries(spec.fields).map(([id,f])=>field(key,id,f,error)));
    };
    const reset=button('重置',()=>{prefs.reset(key);update();});
    line.append(reset);
    details.append(element('summary','参数设置'),fields,error);
    details.ontoggle=()=>{if(details.open)article.scrollIntoView({block:'nearest'});};
    article.append(line,note,details);content.append(article);
    rows.push({check,reset,note,spec,key,update,fields});update();
  }
  function refresh(){
    warning.replaceChildren();
    if(prefs.warning)warning.append(prefs.warning+' ',button('重试',prefs.retry));
    else if(!prefs.ready)warning.textContent='正在读取合约偏好…';
    const unavailable=!['okxLast','okxMark'].includes(view?.source);
    for(const {key,spec,check,reset,note,fields} of rows){
      check.checked=prefs.items[key].on;
      check.disabled=!prefs.ready||unavailable&&!check.checked;
      reset.disabled=!prefs.ready;
      fields.querySelectorAll('input,select').forEach(el=>el.disabled=!prefs.ready);
      note.textContent=prefs.invalid.has(key)?'该项旧参数已隔离，请重置或重新设置':
        unavailable?'切至 OKX 永续标记价或最新价后可用':spec.note;
    }
  }
  refresh();
  return prefs.subscribe(key=>{
    if(key==='load')rows.forEach(row=>row.update());
    refresh();
  });
}
