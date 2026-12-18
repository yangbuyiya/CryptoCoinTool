import {shiftTime} from '../../interval.mjs';
import {element,button} from '../controls.mjs';
import {tools,toolIds} from './settings.mjs';
import {createFeed} from './service.mjs';
import {createOverlay} from './overlay.mjs';
import {labels,brief,details} from './details.mjs';
import {statLines} from './stats.mjs';
import {heatLines,selectedTime} from './heat.mjs';

export function createDerivatives({root,popup,invoke,prefs}){
  const {items}=prefs;
  const bar=element('div');bar.id='derivatives-bar';bar.hidden=true;root.before(bar);
  const overlay=createOverlay(root);
  let frame,enabled=[],open,body,refresh,dirty;
  const buttons={};
  const feed=createFeed({invoke,listen:window.__TAURI__.event.listen,changed:kind=>{
    if(!frame)return;
    if(kind!=='clock')dirty=kind;
    if(refresh!=null)return;
    refresh=requestAnimationFrame(()=>{refresh=null;render(dirty||kind);dirty=null;});
  }});
  function inspect(key){
    const trigger=buttons[key];
    popup.open(trigger,'OKX 永续 · 公开数据',panel=>{
      const list=element('div',null,'contract-detail'),nav=element('nav');
      body=element('section');
      for(const id of enabled){
        const btn=button(labels[id],()=>{
          open=id;
          for(const tab of nav.children)tab.setAttribute('aria-pressed',String(tab===btn));
          list.scrollTop=0;details(body,id,items[id].params,feed,frame);
        });
        btn.setAttribute('aria-pressed',String(key===id));nav.append(btn);
      }
      list.append(nav,body);panel.append(list);
      open=key;details(body,key,items[key].params,feed,frame);
      return ()=>{open=body=null;};
    });
  }
  for(const key of toolIds){
    const node=buttons[key]=button('',()=>inspect(key));
    node.dataset.contractDetail=key;node.setAttribute('aria-expanded','false');bar.append(node);
  }
  function render(kind){
    if(!frame||bar.hidden)return;
    for(const key of enabled){
      const p=items[key].params,button=buttons[key],error=feed.error(key,p);
      const text=brief(key,p,feed,frame.history);
      const title=(key==='events'?'OKX 公开爆仓样本':key==='heatmap'?'清算热力图 · 只比较同列强度':tools[key].name)+' · '+text+
        (error?' · '+error:'')+' · 点击查看详情，参数见指标 → 合约';
      if(button.title!==title){
        button.title=title;
        button.classList.toggle('invalid',!!error);
        button.textContent=(error?'⚠ ':'')+(key==='heatmap'?'':labels[key]+' ')+text;
      }
    }
    if(open&&(kind!=='clock'||open==='funding'))details(body,open,items[open].params,feed,frame);
    if(kind==='clock'&&!items.events.on)return;
    const events=items.events.on?feed.stream.book.recent(feed.end(),items.events.params):[];
    try{overlay.draw(frame,feed.heat,items.heatmap.params,events,feed.end());}
    catch{overlay.clear();}
  }
  function hide(){
    if(open)popup.dismiss(false);
    if(refresh!=null)cancelAnimationFrame(refresh);
    refresh=dirty=null;frame=null;bar.hidden=true;enabled=[];overlay.clear();feed.stop();
  }
  function paint(args){
    frame=args;
    const {view,rows,history}=args;
    enabled=toolIds.filter(k=>items[k].on);
    if(!enabled.length||!['okxLast','okxMark'].includes(view.source)){
      if(!bar.hidden){hide();frame=args;}
      return;
    }
    bar.hidden=false;
    for(const key of toolIds)buttons[key].hidden=!items[key].on;
    const cutoff=history?Math.min(view.now,shiftTime(rows.at(-1).time*1000,view.interval)):null;
    feed.sync(view,cutoff,items);render('paint');
  }
  prefs.subscribe(key=>{
    if(!frame||key==='hover'||key==='warning')return;
    if(open)popup.dismiss(false);
    paint(frame);
  });
  function hover(point){
    if(!frame||bar.hidden||!point.bar)return [];
    const {x,y,bar:candle}=point;
    const at=Math.min(feed.end(),selectedTime(frame,candle,x));
    return [...overlay.hover(x,y),...heatLines(frame,point,feed.heat,items.heatmap.params,feed.end()),
      ...statLines(items,feed.read,at)];
  }
  return {paint,hide,hover};
}
