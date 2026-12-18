import {button,element} from './controls.mjs';
import {rangeOf,validate} from './indicators/registry.mjs';

const choices={supertrend:'超级趋势',ma:'MA 交叉',ema:'EMA 交叉',swing:'自动水平线',channel:'动态撑压线',zone:'撑压区域',trend:'趋势撑压线'};
const labels=(kind)=>kind==='supertrend'?['翻多','翻空']:['ma','ema'].includes(kind)?['金叉','死叉']:['突破阻力','跌破支撑'];
function select(name,pairs,value){
  const s=element('select');s.setAttribute('aria-label',name);
  for(const [id,text] of pairs)s.add(new Option(text,id));
  s.value=value;
  return s;
}
export function createConditions({popup,panel,invoke}){
  const trigger=document.querySelector('#chart-conditions');
  let ctx,content,tab='规则',editing,epoch=0,saving=false;
  const error=element('div',null,'chart-error');
  const shown=()=>popup.shown(trigger);
  const owner=()=>ctx.view.ownerSymbol||ctx.view.symbol;
  function defaults(kind){
    const items=panel.items;
    if(['ma','ema'].includes(kind)){
      const [fast,slow]=[1,2].map(i=>items.get(kind+i).params.period).sort((a,b)=>a-b);
      return {fast,slow};
    }
    return {...items.get(kind).params};
  }
  async function send(action,rule,condition){
    if(saving)return;
    saving=true;error.textContent='正在保存…';
    const ticket=++epoch;
    try{
      await invoke('indicator_edit',{action,id:rule?.id||0,revision:rule?.revision||0,condition});
      if(ticket===epoch&&shown()){editing=null;tab='规则';show();}
    }catch(e){if(ticket===epoch)error.textContent=String(e.message||e);}
    finally{saving=false;}
  }
  function edit(rule){
    const {symbol,interval,source}=ctx.view;
    const c=editing=rule?structuredClone(rule.condition):{
      symbol,owner:owner(),interval,version:1,kind:'supertrend',params:defaults('supertrend'),up:true
    };
    const form=element('section',null,'condition-form');
    form.append(element('strong',rule?'编辑 · '+rule.label:'新建 · '+symbol+' · '+interval+' · '+({okxMark:'标记价',okxLast:'成交价'}[source]||'现货')));
    const kind=select('指标条件',Object.entries(choices),c.kind);
    const fields=element('section',null,'condition-form');
    function refresh(){
      fields.replaceChildren();
      const direction=select('触发方向',labels(c.kind).map((t,i)=>[String(!i),t]),String(c.up));
      direction.onchange=()=>{c.up=direction.value==='true';};
      fields.append(direction);
      const group=element('section',null,'indicator-params');
      for(const k of Object.keys(c.params)){
        const [title,min,max,step]=rangeOf(k),label=element('label',title),input=element('input');
        Object.assign(input,{type:'number',min,max,step:step||1,value:c.params[k],name:k});
        input.oninput=()=>{c.params[k]=input.valueAsNumber;};
        label.append(input);group.append(label);
      }
      fields.append(group);
    }
    kind.onchange=()=>{c.kind=kind.value;c.params=defaults(c.kind);refresh();};
    refresh();form.append(kind,fields,element('small','按已收盘 K 线判断，仅触发一次。保存后参数独立，关闭看板仍监测。'));
    const submit=button('保存并启用',()=>{
      error.textContent=validate({params:c.params},c.params)||'';
      if(!error.textContent)send('save',rule,c);
    });
    submit.id='condition-save';form.append(submit);
    if(rule)form.append(button('取消编辑',()=>{tab='规则';show();}));
    content.append(form);
  }
  async function show(rule){
    editing=null;const ticket=++epoch;
    error.textContent='';const tabs=element('nav');content.replaceChildren(tabs,error);
    for(const name of ['规则','新建','记录']){
      const b=button(name,()=>{tab=name;show();});
      b.setAttribute('aria-pressed',String(name===tab));
      if(name==='新建')b.disabled=ctx.history||!ctx.bars.length;
      tabs.append(b);
    }
    if(tab==='新建'&&(!ctx.history||rule)){edit(rule);return;}
    try{
      const data=await invoke('indicator_list');
      if(!shown()||ticket!==epoch)return;
      const history=tab==='记录',rows=(history?data.history:data.rules).filter(r=>r.condition.owner===owner());
      if(!rows.length)content.append(element('small',history?'这个自选暂无指标记录':'这个自选暂无指标提醒。可在实时看板新建。'));
      for(const r of rows){
        const item=element('article');item.dataset.conditionId=r.id;
        item.append(element('strong',r.label),element('small',Object.entries(r.condition.params).map(([k,v])=>rangeOf(k)[0]+' '+v).join(' · ')));
        if(history){
          item.append(element('small',new Date(r.time).toISOString().slice(0,16)+' UTC · 收盘 '+r.price+(r.level!=null?' · 原价位 '+r.level:'')+(r.recovered?' · 恢复检测':'')+' · '+r.delivery));
        }else{
          const actions=element('div',null,'condition-actions');
          actions.append(element('small',r.status),button('编辑',()=>{tab='新建';show(r);}),
            button(r.active?'暂停':'启用',()=>send(r.active?'pause':'enable',r)),
            button('删除',e=>{e.currentTarget.textContent='确认删除';e.currentTarget.onclick=()=>send('delete',r);}));
          item.append(actions);
        }
        content.append(item);
      }
    }catch(e){if(epoch===ticket)error.textContent=String(e.message||e);}
  }
  trigger.onclick=()=>popup.open(trigger,'指标提醒',root=>{
    content=element('div',null,'condition-panel');root.append(content);tab='规则';show();
    return ()=>{epoch++;error.remove();content=editing=null;};
  });
  window.__TAURI__.event.listen('indicator-events',()=>{if(shown()&&!editing&&!saving)show();});
  return {update(context){ctx=context;}};
}
