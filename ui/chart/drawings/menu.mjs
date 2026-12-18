import {button,element} from '../controls.mjs';
import {priceText} from '../../trend-view.mjs';
import {ratios,retrace,validLevels} from './model.mjs';

const stamp=t=>new Date(t*1000).toISOString().slice(0,16).replace('T',' ');
function action(name,text,click){
  const b=button(text,click);
  b.dataset.fibAction=name;
  return b;
}

function ratioEditor(line,apply){
  const form=element('form',null,'fib-ratios'), options=element('div');
  const levels=[...new Set([...ratios,...line.ratios])].sort((a,b)=>a-b);
  const input=element('input'), warning=element('small','','invalid');
  input.type='number';input.min=0;input.max=100;input.step='any';input.placeholder='自定义';
  input.setAttribute('aria-label','自定义回撤比例');
  for(const p of levels){
    const label=element('label'), check=element('input');
    check.type='checkbox';check.value=p;check.checked=line.ratios.includes(p);
    label.append(check,p+'%');options.append(label);
  }
  const save=element('button','应用');
  save.type='submit';
  form.onsubmit=e=>{
    e.preventDefault();
    const selected=[...options.querySelectorAll(':checked')].map(node=>Number(node.value));
    if(input.value)selected.push(input.valueAsNumber);
    const values=[...new Set(selected)].sort((a,b)=>a-b);
    if(!validLevels(values)){warning.textContent='请选择 1 至 16 个比例，范围为 0% 到 100%';return;}
    apply(values);
  };
  const footer=element('div');
  footer.append(input,'%',button('恢复默认',()=>apply([...ratios])),save);
  form.append(options,footer,warning);
  return form;
}

export function drawingMenu(node,{lines,begin,replace,error,retry,ready}){
  const scroller=element('div',null,'fib-manager');
  node.append(scroller);
  if(error){
    const note=element('div',error,'chart-error');
    note.append(' ',button('重试',retry));scroller.append(note);
  }
  if(!ready){
    if(!error)scroller.append(element('small','正在加载画线…'));
    return;
  }
  const start=button('新建回撤',begin);
  start.id='fib-new';
  const nav=element('nav');
  nav.append(start,element('small','依次点起点、终点，Esc 取消'));
  scroller.append(nav);
  if(!lines.length)scroller.append(element('small','当前市场还没有画线。已完成的画线可拖动圆点调整。'));
  for(const line of [...lines].reverse()){
    const row=element('article'), header=element('div'), options=element('div');
    const change=patch=>replace(line,{...line,...patch});
    const arrow=priceText(line.start.price)+' → '+priceText(line.end.price);
    header.append(element('strong',arrow),action('toggle',line.hidden?'显示':'隐藏',()=>change({hidden:!line.hidden})));
    const editor=ratioEditor(line,values=>change({ratios:values}));
    editor.hidden=true;
    const configure=action('ratios','比例',()=>{
      editor.hidden=!editor.hidden;
      configure.setAttribute('aria-expanded',String(!editor.hidden));
    });
    options.append(
      action('reverse','反向',()=>change({start:line.end,end:line.start})),
      configure,
      action('delete','删除',()=>replace(line,null)),
    );
    const times=stamp(line.start.time)+' → '+stamp(line.end.time)+' UTC';
    const values=line.ratios.map(p=>p+'% '+priceText(retrace(line,p))).join(' · ');
    row.append(header,element('small',times),element('small',values),options,editor);
    if(line.hidden)row.className='fib-off';
    scroller.append(row);
  }
}
