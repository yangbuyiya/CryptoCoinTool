import {createPopup,element} from './controls.mjs';
import {createEngine} from './indicators/engine.mjs';
import {indicatorPanel} from './indicators/panel.mjs';
import {createGuide} from './guide/index.mjs';
import {drawMain,readValues,describeLevels,priceLimits} from './renderers/series.mjs';
import {paneRenderer} from './renderers/pane.mjs';
import {loadDaily,loadPrefix} from './market-daily.mjs';
import {createAccountOverlay} from './account/index.mjs';
import {createDrawings} from './drawings/index.mjs';
import {createConditions} from './conditions.mjs';

export function createStudio({root,canvas,svg,label,redraw}){
  const invoke=window.__TAURI__.core.invoke;
  const popup=createPopup({root});
  const engine=createEngine({invoke,loadDaily,loadPrefix,redraw});
  const guide=createGuide(popup,()=>panel.items);
  const panel=indicatorPanel({popup,guide,invoke,redraw,retry:engine.retry});
  const inspect=document.querySelector('#chart-inspect');
  const drawing=createDrawings({root,canvas,popup,redraw,invoke,svg});
  const account=createAccountOverlay({root,redraw});
  const conditions=createConditions({popup,invoke,panel});
  const main=svg(canvas,'g',{'clip-path':'url(#structure-clip)','data-indicator-lines':''});
  const pane=svg(canvas,'g',{'data-indicator-pane':''});
  let active=[],selected,ctx,paneRead,info=[],point;
  inspect.setAttribute('role','button');
  inspect.setAttribute('aria-expanded','false');
  inspect.title='展开读数与撑压确认时间';
  inspect.onkeydown=e=>{if(['Enter',' '].includes(e.key)){e.preventDefault();inspect.click();}};
  inspect.onclick=()=>{
    const index=point?.bars===ctx.bars?point.index:ctx.index;
    const bar=ctx.bars[index];
    if(!bar)return;
    const time=new Date(bar.time*1000).toISOString().slice(0,16).replace('T',' ');
    popup.open(inspect,time+' UTC · 已收盘 K 线',panel=>{
      const body=element('div');
      for(const value of readings(index))body.append(element('article',value));
      for(const text of describeLevels(active,index,ctx.bars))body.append(element('small',text));
      panel.append(body);
    });
  };
  const readings=index=>readValues(active,index,ctx.view.source==='okxLast'?'张':'基础币',ctx.bars);
  function prepare(context){
    if(ctx?.bars!==context.bars)point=null;
    ctx=context;conditions.update(context);
    active=engine.sync({...ctx,items:panel.items});
    selected=panel.sync(ctx,active);
    const custom=active.find(r=>r.key==='macd');
    const macd=panel.items.get('macd').params;
    const macdTitle='MACD '+[macd.fast,macd.slow,macd.signal].join(' ');
    const values=custom&&Array.from({length:ctx.span.end-ctx.span.start},(_,i)=>{
      const j=ctx.span.start+i,s=custom.output?.series;
      return s?.hist[j]!=null?{dif:s.dif[j],dea:s.dea[j],hist:s.hist[j]}:null;
    });
    return {extra:!!selected,values,macdTitle,limits:priceLimits(active,ctx)};
  }
  function paint(geom,rows){
    paneRead=null;main.replaceChildren();pane.replaceChildren();
    if(!geom){account.hide();drawing.hide();inspect.hidden=true;return;}
    const args={view:ctx.view,geom,rows,history:ctx.history};
    for(const row of active){
      const {spec}=row.item;
      try{
        if(row.key===selected)paneRead=paneRenderer({group:pane,svg,label,geom,span:ctx.span,row});
        else if(!spec.pane&&!spec.legacy&&row.output){
          const group=svg(main,'g',{'data-indicator-line':row.key});
          (spec.render||drawMain)(group,svg,row,geom,ctx.span);
        }
      }catch{row.error='绘制失败';row.output=null;}
    }
    try{drawing.draw(args);}catch{drawing.hide();}
    try{account.draw(args);}catch{account.hide();}
  }
  function read(i,latest){
    const lastClosed=latest&&ctx.span.start+i>=ctx.bars.length;
    paneRead?.(i-Number(lastClosed));
    ctx.index=ctx.span.start+i-Number(lastClosed);
    if(!latest&&ctx.index<ctx.bars.length)point={index:ctx.index,bars:ctx.bars};
    info=readings(ctx.index);
    inspect.hidden=!info.length;
    inspect.textContent=(lastClosed?'上根收盘 · ':'')+info.join('　');
  }
  function hide(){
    popup.dismiss(false);drawing.hide();account.hide();engine.clear();active=[];paneRead=null;
    inspect.hidden=true;point=null;main.replaceChildren();pane.replaceChildren();
  }
  return {prepare,paint,read,hide,dismiss:()=>account.dismiss?.()||popup.back()||popup.dismiss()||drawing.dismiss()};
}
