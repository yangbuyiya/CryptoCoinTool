import {button,element} from '../controls.mjs';
import {topics,groups,findTopics,parameters} from './catalog.mjs';
import {diagram} from './diagrams.mjs';
import {summary} from '../derivatives/settings.mjs';
import {prefs} from '../derivatives/preferences.mjs';

const paths={
  book:'M12 6Q7 3 2 5V19Q7 17 12 20Q17 17 22 19V5Q17 3 12 6V20 M5 12.5l2-3 2 1.5 M15 12l2-2 2 1 1-3',
  help:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M8.7 9a3.35 3.35 0 1 1 5 2.9Q12 13 12 14.3 M12 17.4v.2',
  search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6',
  next:'M9 5l7 7-7 7'
};
function icon(key){
  const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg'),path=document.createElementNS(ns,'path');
  svg.setAttribute('viewBox','0 0 24 24');
  svg.setAttribute('aria-hidden','true');svg.classList.add('guide-icon');
  path.setAttribute('d',paths[key]);svg.append(path);
  return svg;
}
const introductions={
  合约:'OKX 永续专用。公开爆仓描述已发生的样本，热力图展示本地估算的相对强度，均无需连接账户。',
  撑压线:'下跌时，留意价格曾在哪里止跌，这叫支撑。上涨时，留意价格曾在哪里回落，这叫阻力。',
  主图:'直接叠在蜡烛上，比较价格、趋势和波动范围。MA 和 EMA 各有三条线，可分别调周期。',
  副图:'在蜡烛下方看动量或波动。MACD 独立显示，RSI、KDJ 和 ATR 可在工具栏切换。',
  量能:'从成交时间、加权均价和价格分布三个角度看成交量。标记价图没有成交量。',
  工具:'从一根蜡烛开始，了解行情来源、画线、提醒和账户图层。'
};
function detail(topic,values){
  const body=element('div',null,'guide-detail');
  body.tabIndex=0;
  const summary=element('div',null,'guide-purpose');
  summary.append(element('strong',topic.purpose));body.append(summary);
  const chart=diagram(topic.id);
  if(chart){
    summary.append(element('span','示意图'));
    const figure=element('figure');
    figure.append(chart);body.append(figure);
  }
  const section=(name,text,cls)=>{
    const p=element('p',null,cls);
    p.append(element('b',name),text);body.append(p);
  };
  section('怎么看',topic.meaning);
  section('举个例子',topic.example,'guide-example');
  if(values)body.append(element('div','当前参数　'+values,'guide-values'));
  section(topic.group==='工具'?'怎么用':values?'怎么调':'使用条件',topic.tuning);
  section('注意',topic.caution,'guide-caution');
  return body;
}
export function createGuide(popup,getItems){
  const trigger=document.querySelector('#chart-guide');
  trigger.prepend(icon('book'));
  function show(origin,topic,key){
    const values=topic.group==='合约'?summary(topic.id,prefs.items[topic.id].params):parameters(topic,getItems(),key);
    popup.detail(origin,topic.title,detail(topic,values));
  }
  function helpButton(spec){
    const topic=topics.get(spec.id);
    if(!topic)return;
    const b=button(null,()=>show(b,topic,spec.key),'guide-help');
    b.title='查看'+spec.name+'说明';
    b.setAttribute('aria-label',b.title);
    b.dataset.guideHelp=spec.key;
    b.append(icon('help'));return b;
  }
  function home(panel){
    const body=element('div',null,'guide-home'),filter=element('div',null,'guide-filter');
    const field=element('label'),query=element('input'),nav=element('nav');
    const intro=element('p'),list=element('div',null,'guide-list');
    query.type='search';query.placeholder='搜索指标或用途，如均线、突破、标记价';
    query.setAttribute('aria-label','搜索全部指南');
    intro.setAttribute('role','status');
    field.append(icon('search'),query);filter.append(field,nav);
    body.append(filter,intro,list);panel.append(body);
    let group=groups[0];
    function refresh(){
      const result=findTopics(group,query.value),searching=!!query.value.trim();
      intro.textContent=searching?(result.length?'找到 '+result.length+' 项说明':'没有找到相关说明，试试其他关键词。'):introductions[group];
      for(const b of nav.children)b.setAttribute('aria-pressed',String(!searching&&b.textContent===group));
      list.replaceChildren();
      for(const topic of result){
        const b=button(null,()=>show(b,topic));
        b.dataset.guideTopic=topic.id;
        const label=element('span');
        label.append(element('strong',topic.title),element('small',topic.purpose));
        b.append(label,icon('next'));list.append(b);
      }
      body.scrollTop=0;
    }
    for(const name of groups)nav.append(button(name,()=>{group=name;query.value='';refresh();}));
    query.oninput=refresh;
    query.onkeydown=e=>{
      if(e.isComposing)return;
      if(e.key==='Enter'){e.preventDefault();list.firstElementChild?.click();}
      if(e.key==='Escape'&&query.value){e.preventDefault();query.value='';refresh();}
    };
    refresh();
  }
  trigger.onclick=()=>popup.open(trigger,'看图指南',home);
  return {helpButton};
}
