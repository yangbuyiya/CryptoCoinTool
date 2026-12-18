import {barSummary,pointerPrice,formatPointer} from './model.mjs';
import {indexLevels} from './levels.mjs';
import {createCard,details} from './card.mjs';

export function createHover({root,canvas,prefs,extras}){
  const card=createCard(root);
  const container=root.closest('#chart-content');
  let frame,current;
  function clear(){card.hide();current=null;}
  function paint(geom,rows,ctx,active){
    clear();
    frame=geom?{geom,rows,view:ctx.view,start:ctx.span.start,query:indexLevels(active,geom,ctx.span)}:null;
  }
  const blocked=()=>canvas.matches('.dragging,.fib-handle,.fib-dragging')||
    container.querySelector('#chart-fib[aria-pressed=true], #chart-layers[open], .chart-popup:not([hidden]), .account-chart-card:not([hidden])');
  function read(i,latest,x,y,profileRead){
    if(!frame||!Number.isFinite(x)||!Number.isFinite(y)||blocked()){
      profileRead?.();clear();return;
    }
    const profile=profileRead?.(x,y,prefs.hover);
    if(!prefs.hover){clear();return;}
    const {geom,view,rows,start,query}=frame;
    const price=pointerPrice(geom,x,y);
    const bar=latest?null:rows[i];
    if(price==null&&!bar){clear();return;}
    const index=bar?start+i:null;
    const summary=barSummary(view,bar);
    const hits=price==null?[]:query(x,y);
    const extra=extras({x,y,index,bar,latest});
    current={geom,x,y,price:price==null?null:formatPointer(geom,price,view.quote?.price),hits,summary,profile,extra};
    card.show(current);
  }
  function inspect(popup,trigger){
    if(!current||!prefs.hover||blocked())return false;
    const lines=details(current);
    clear();
    popup.open(trigger,'悬浮明细 · 指针位置快照',panel=>{
      const body=document.createElement('div');
      for(const text of lines){
        const line=document.createElement('article');
        line.textContent=text;body.append(line);
      }
      panel.append(body);
    });
    return true;
  }
  prefs.subscribe(key=>{if((key==='hover'||key==='load')&&!prefs.hover)clear();});
  return {paint,read,inspect,hide(){clear();frame=null;}};
}
