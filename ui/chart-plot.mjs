import {priceText} from './trend-view.mjs';
import {centerGeometry,analyzeHistory} from './generated/trend-engine.mjs';
import {createPager} from './chart-history.mjs';
import {shiftTime} from './interval.mjs';
import {groupRules,alertLabels} from './chart-alerts.mjs';
import {chartWindow,zoomAt} from './chart-viewport.mjs';
import {levelsFor,createLabels} from './chart-levels.mjs';
import {createStudio} from './chart/studio.mjs';
import {barAt} from './chart/hover/model.mjs';

const ns='http://www.w3.org/2000/svg';
const tone=b=>b.close>b.open?'up':b.close<b.open?'down':'muted';
const utc=t=>new Date(t*1000).toISOString().slice(5,16).replace('T',' ');
const compact=new Intl.NumberFormat('en-US',{notation:'compact',maximumFractionDigits:2});
const color=b=>'var(--'+tone(b)+')';
const pixel=n=>Math.round(n)+.5;
const set=(node,attrs)=>{
  for(const [k,v] of Object.entries(attrs)) if(node.getAttribute(k)!==String(v)) node.setAttribute(k,v);
  return node;
};
function svg(parent,tag,attrs={}) {
  const node=document.createElementNS(ns,tag);
  parent.append(node);
  return set(node,attrs);
}
function label(group,x,y,value,fill='var(--muted)',anchor='start') {
  const text=svg(group,'text',{x,y,fill,'text-anchor':anchor});
  text.textContent=value;
  return text;
}
function path(group,d,stroke,attrs={}) {
  return svg(group,'path',{d,stroke,fill:'none',...attrs});
}
export function layout(width,height,rows,layers,reserve=0,prices=[]) {
  const bottom=height-22, vol=layers.volume?Math.round(bottom*.16):0, macd=layers.macd?Math.round(bottom*.23):0;
  const extra=layers.extra?Math.round(bottom*.21):0, main=bottom-vol-macd-extra;
  const low=Math.min(...rows.map(b=>b.low),...prices),high=Math.max(...rows.map(b=>b.high),...prices);
  const range=high-low || Math.max(Math.abs(high)*.01,1e-12);
  const axis=Math.max(82,Math.max(priceText(low).length,priceText(high).length)*6.4+16);
  const right=width-axis, step=(right-reserve-17)/Math.max(1,rows.length);
  const x=i=>pixel(9+(i+.5)*step);
  const y=p=>15+(high-p)/range*(main-30);
  return {width,height,bottom,main,vol,macd,extra,right,step,x,y,high,low,range,reserve};
}

export function createPlot(root,activate,visible) {
  const canvas=root.querySelector('svg'), readout=document.querySelector('#chart-readout');
  const [grid,structures,bands,candles,indicators,last,legend,cursor]=Array.from({length:8},()=>svg(canvas,'g'));
  const clip=svg(svg(svg(canvas,'defs'),'clipPath',{id:'structure-clip'}),'rect');
  const markers=svg(canvas,'g');
  const signalNote=document.createElement('div');
  signalNote.id='chart-signal';signalNote.hidden=true;root.append(signalNote);
  const turns=new Map();
  function drawTurns(result){
    markers.replaceChildren();turns.clear();
    if(!options.signals)return;
    const stamp=ms=>new Date(ms).toISOString().slice(0,16).replace('T',' ');
    for(const t of result.turns){
      if(t.index<span.start || t.index>=span.end || t.confirmedAt>=span.end)continue;
      const i=t.index-span.start,at=geom.x(i),y=geom.y(t.price)+(t.top?-5:5);
      const close=shiftTime(series[t.confirmedAt].time*1000,current.interval);
      const text=(t.top?'顶':'底')+'分型 · 极值 '+stamp(t.time*1000)+' · 已确认 '+stamp(close)+' UTC';
      turns.set(i,text);
      const h=t.top?-5:5;
      svg(markers,'path',{'data-turn':text,d:'M'+at+' '+y+'l-3 '+h+'h6Z',fill:'var(--link)'});
    }
  }
  set(structures,{'clip-path':'url(#structure-clip)'});
  function drawStructures(result){
    structures.replaceChildren();
    const {x,y,right,reserve,step,low,high,main}=geom;
    const viewport={...span,left:9,right:right-reserve,top:15,bottom:main-15,step,minPrice:low,maxPrice:high};
    set(clip,{x:8,y:1,width:viewport.right-8,height:main-2});
    if(options.centers) for(const [kind,items,paint] of [
      ['笔中枢',result.strokeCenters,'var(--fast)'],['线段中枢',result.centers,'var(--slow)']]){
      for(const center of items){
        const box=centerGeometry(center,viewport);
        if(!box)continue;
        const {x,y,width,height,visibleTop,visibleBottom}=box;
        const rect=svg(structures,'rect',{x,y,width,height,fill:paint,'fill-opacity':.08,stroke:paint,
          'data-center':kind,'stroke-dasharray':kind==='笔中枢'?'3 3':'none'});
        svg(rect,'title').textContent=kind;
        if(width>50)label(structures,x+2,kind==='笔中枢'?visibleTop-3:visibleBottom+10,kind,paint);
      }
    }
    for(const key of ['strokes','segments']){
      if(!options[key])continue;
      const segment=key==='segments';
      for(const {from,to,confirmed} of result[key]){
        if(!confirmed || to.index<span.start || from.index>=span.end)continue;
        const point=p=>x(p.index-span.start)+' '+y(p.price);
        path(structures,'M'+point(from)+'L'+point(to),segment?'var(--slow)':'var(--fast)',
          {'data-structure':key,'stroke-width':segment?2:1.1});
      }
    }
  }
  const labels=createLabels(root,tag=>activate(tag,current));
  let rules=[];
  const fixed=alertLabels(root,id=>window.dispatchEvent(new CustomEvent('chart-edit-alert',{detail:{id,symbol:current.symbol}})));
  const alertPaths=svg(canvas,'g');
  function drawAlerts(groups){
    alertPaths.replaceChildren();
    for(const t of fixed(groups,geom)){
      const at=t.anchorY;
      path(alertPaths,'M6 '+at+'H'+(geom.right-geom.reserve),'var(--link)',{'stroke-width':1.25,opacity:.85});
      if(t.boxY>at || t.boxY+21<at)path(alertPaths,'M6 '+at+'V'+(t.boxY+10),'var(--link)');
    }
  }
  const side=document.querySelector('#chart-side');
  let manual;
  side.onchange=()=>{manual=side.value;draw(current,options,true);};
  function plan(view){
    const f=view.entry?.result.forecast;
    const sides=['long','short'].filter(k=>f?.status==='ready'&&f.direction!=='neutral'&&f[k]?.status==='ready');
    const key=sides.join('/')+f?.direction;
    if(side.dataset.key!==key){
      side.dataset.key=key;
      side.replaceChildren(...sides.map(k=>new Option((k==='long'?'做多':'做空')+(k===f.direction?' · 主':' · 备选'),k)));
    }
    if(!sides.includes(manual))manual=undefined;
    side.value=manual??f?.direction??'';
    side.hidden=!options.plans || !sides.length || anchor!==null;
    if(!options.plans)return [];
    return levelsFor(view,manual,anchor!==null);
  }
  function drawLevels(tags){
    bands.replaceChildren();
    const placed=labels(tags,geom);
    if(!placed)return;
    const {right,reserve,y}=geom, edge=right-reserve;
    for(const tag of placed){
      const stroke=tag.range?'var(--link)':tag.id==='stop'||tag.id==='resistance'?'var(--amber)':'var(--down)';
      const at=tag.anchorY, left=Math.max(8,edge*.4);
      if(tag.range)svg(bands,'rect',{x:left,width:edge-left,y:y(tag.range[1]),height:Math.max(1,y(tag.range[0])-y(tag.range[1])),fill:stroke,opacity:.14});
      path(bands,'M'+left+' '+at+'H'+edge,stroke,{'stroke-dasharray':'4 3',opacity:.78});
      path(bands,'M'+edge+' '+at+'L'+(edge+15)+' '+(tag.boxY+tag.height/2),stroke);
      svg(bands,'circle',{cx:edge,cy:at,r:2,fill:stroke});
    }
  }
  const nodes=new Map();
  let current,geom,rows=[],values=[],hover,price;
  let anchor=null,countOverride,span,series=[],options,drag;
  let macdTitle;
  const studio=createStudio({root,canvas,svg,label,redraw(){
    if(current&&visible())draw(current,options,true);
  }});
  const history=document.querySelector('#chart-back');
  const older=document.createElement('button');
  older.id='chart-older';older.hidden=true;root.append(older);
  const pager=createPager({visible,analyze:analyzeHistory,
    load:args=>window.__TAURI__.core.invoke('hourly_history',args),
    changed:()=>{
      if(!pager.state?.busy)drag=null;
      draw(current,options,true);
    }});
  older.onclick=()=>pager.older(current);
  function seek(index){
    const follow=index===series.length && !pager.state?.trimmed;
    if(follow)pager.reset();
    anchor=follow?null:series[index-1]?.time??null;
  }
  function move(end){
    const index=Math.max(span.end-span.start,Math.min(series.length,end));
    seek(index);
    clearPointer();
    draw(current,options,true);
    if(anchor!==null && span.start===0 && !pager.state?.error) pager.older(current);
  }
  function zoom(factor,fraction=1){
    if(!geom || !series.length)return;
    const next=zoomAt(span,factor,fraction,series.length);
    countOverride=next.count;
    seek(next.end);
    draw(current,options,true);
  }
  function reset(){
    pager.reset();
    anchor=null; countOverride=undefined; clearPointer(); drag=null;
    if(current) draw(current,options,true);
  }
  document.querySelector('#chart-reset').onclick=reset;
  document.querySelector('#chart-in').onclick=()=>zoom(.8);
  document.querySelector('#chart-out').onclick=()=>zoom(1.25);
  canvas.ondblclick=reset;
  canvas.addEventListener('wheel',e=>{
    if(!geom)return;
    e.preventDefault();
    zoom(e.deltaY<0?.8:1.25,(e.offsetX-9)/(geom.step*rows.length));
  },{passive:false});
  canvas.onpointerdown=e=>{
    if(!geom||e.button!==0)return;
    clearPointer();read();
    canvas.setPointerCapture(e.pointerId);
    drag={x:e.clientX,end:span.end,step:geom.step};
    canvas.classList.add('dragging');
  };
  canvas.onlostpointercapture=()=>{drag=null;canvas.classList.remove('dragging');};
  function drawGrid(){
    const {main,vol,bottom,right,x,y,high,range}=geom;
    grid.replaceChildren();
    const ticks=Math.max(2,Math.floor(main/50));
    for(let i=0;i<=ticks;i++){
      const p=high-range*i/ticks, top=pixel(y(p));
      path(grid,'M0 '+top+'H'+right,'var(--chart-grid)');
      const digits=Math.max(0,Math.min(18,1-Math.floor(Math.log10(range/ticks))));
      label(grid,right+6,top+3,p.toFixed(digits));
    }
    for(const edge of new Set([main,main+vol,bottom])) path(grid,'M0 '+pixel(edge)+'H'+right,'var(--edge)');
    const stride=Math.max(1,Math.ceil(100/geom.step));
    for(let i=0;i<rows.length;i+=stride){
      path(grid,'M'+x(i)+' 0V'+bottom,'var(--chart-grid)');
      if(x(i)+36<right)label(grid,Math.max(5,x(i)-32),bottom+15,utc(rows[i].time));
    }
    label(grid,right+6,bottom+15,'UTC');
  }
  function drawSeries(){
    const {main,vol,bottom,right,macd,step,x,y}=geom;
    const maxVolume=Math.max(...rows.map(b=>b.volume),1e-12);
    const peak=Math.max(1e-15,...values.flatMap(v=>v?[Math.abs(v.hist),Math.abs(v.dif),Math.abs(v.dea)]:[]));
    const zero=bottom-(macd-15)/2, scale=(macd-19)/2/peak;
    const used=new Set();
    const w=Math.max(1,Math.floor(step*.64));
    rows.forEach((b,i)=>{
      used.add(b.time);
      let node=nodes.get(b.time);
      if(!node){
        const group=svg(candles,'g',{'data-time':b.time});
        node={group,wick:svg(group,'path'),body:svg(group,'rect'),volume:svg(group,'rect'),hist:svg(group,'rect')};
        nodes.set(b.time,node);
      }
      const paint=color(b),left=Math.round(x(i)-w/2);
      set(node.wick,{stroke:paint,d:'M'+x(i)+' '+y(b.high)+'V'+y(b.low)});
      set(node.body,{x:left,width:w,y:Math.min(y(b.open),y(b.close)),height:Math.max(1,Math.abs(y(b.open)-y(b.close))),fill:paint});
      const vh=vol?Math.max(0,vol-18)*b.volume/maxVolume:0;
      set(node.volume,{x:left,width:w,y:main+vol-vh,height:vh,fill:paint,opacity:.7});
      const h=macd && values[i]?values[i].hist*scale:0;
      set(node.hist,{x:left,width:w,y:zero-Math.max(h,0),height:Math.abs(h),fill:h>=0?'var(--up)':'var(--down)',opacity:.73});
    });
    for(const [time,node] of nodes) if(!used.has(time)){node.group.remove();nodes.delete(time);}
    indicators.replaceChildren();
    if(macd){
      path(indicators,'M0 '+zero+'H'+right,'var(--edge)');
      for(const [key,stroke] of [['dif','var(--fast)'],['dea','var(--slow)']]){
        let d='';
        values.forEach((v,i)=>{if(v)d+=(d?'L':'M')+x(i)+' '+(zero-v[key]*scale);});
        if(d) path(indicators,d,stroke,{'stroke-width':1.25});
      }
    }
  }
  function drawPrice(){
    last.replaceChildren();
    if(!price?.price || anchor!==null) return;
    const {right,width,y,main}=geom;
    const at=Math.max(9,Math.min(main-10,y(Number(price.price.replaceAll(',','')))));
    const fill=price.stale?'var(--dim)':price.negative?'var(--down)':'var(--up)';
    path(last,'M0 '+at+'H'+right,fill,{'stroke-dasharray':'3 4',opacity:.8});
    svg(last,'rect',{x:right,y:at-9,width:width-right,height:18,fill,rx:2});
    label(last,right+4,at+3,price.price,'white');
  }
  function read(){
    if(frame!=null)cancelAnimationFrame(frame);
    frame=null;
    hover=barAt(geom,rows.length,hoverX,hoverY);
    cursor.replaceChildren();legend.replaceChildren();readout.replaceChildren();
    signalNote.hidden=!rows.length || !turns.has(hover);
    if(!signalNote.hidden)signalNote.textContent=turns.get(hover);
    if(!rows.length)return;
    const {x,vol,macd,main,bottom,right}=geom;
    const i=hover==null?rows.length-1:Math.min(rows.length-1,hover);
    const b=rows[i], m=values[i];
    studio.read(i,hover==null,hoverX,hoverY);
    if(hover!=null||hoverX!=null&&hoverX>=0&&hoverX<right&&hoverY>=0&&hoverY<main){
      const vertical=hover==null?'':'M'+x(i)+' 0V'+bottom+' ';
      path(cursor,vertical+'M0 '+hoverY+'H'+right,'var(--muted)',{'stroke-dasharray':'3 3'});
    }
    if(hover!=null){
      const at=Math.min(right-78,Math.max(0,x(i)-39));
      svg(cursor,'rect',{x:at,y:bottom,width:78,height:20,fill:'var(--edge)',rx:3});
      label(cursor,at+5,bottom+14,utc(b.time),'var(--text)');
    }
    readout.append(utc(b.time));
    for(const [title,k] of [['开','open'],['高','high'],['低','low'],['收','close']]){
      const span=document.createElement('span'),value=document.createElement('b');
      span.dataset.tone=tone(b);value.textContent=priceText(b[k]);span.append(title+' ',value);readout.append(span);
    }
    if(b===current.bar){
      const em=document.createElement('em');em.textContent=b.closed?'待确认':'形成中';readout.append(em);
    }
    if(vol) label(legend,10,main+13,(current.source==='okxLast'?'成交量(张)  ':'成交量  ')+compact.format(b.volume),'var(--text)');
    if(macd){
      const top=main+vol+geom.extra+13;
      label(legend,10,top,macdTitle,'var(--text)');
      for(const [k,left,paint] of [['dif',104,'var(--fast)'],['dea',245,'var(--slow)'],['hist',386,'var(--muted)']]){
        label(legend,left,top,k.toUpperCase()+' '+(m?Number(m[k].toPrecision(5)):'—'),paint);
      }
    }
  }
  let hoverX,hoverY,frame,client;
  function clearPointer(){
    if(frame!=null)cancelAnimationFrame(frame);
    frame=hoverX=hoverY=hover=client=null;
  }
  canvas.onpointermove=e=>{
    if(!geom || !rows.length)return;
    if(drag){
      const delta=Math.round((e.clientX-drag.x)/drag.step);
      if(span.end!==drag.end-delta)move(drag.end-delta);
      return;
    }
    hoverX=e.offsetX;hoverY=e.offsetY;
    client={x:e.clientX,y:e.clientY};
    if(frame==null)frame=requestAnimationFrame(read);
  };
  canvas.onpointerleave=()=>{clearPointer();read();};
  function draw(view,layers,force=false){
    options=layers;
    const switching=view.symbol!==current?.symbol || view.interval!==current?.interval || view.ownerSymbol!==current?.ownerSymbol;
    if(switching){
      clearPointer();
      studio.hide();
      pager.reset();
      hover=drag=anchor=null; countOverride=manual=undefined;
    }
    const changed=force || switching || view.entry!==current?.entry || view.bar!==current?.bar ||
      view.state!==current?.state || view.quote?.stale!==current?.quote?.stale;
    const refreshPrice=price!==view.quote;
    price=view.quote;
    current=view;
    if(!changed){if(geom && refreshPrice)drawPrice();return;}
    const page=pager.state;
    const buffered=page?.result && anchor!==null;
    const all=buffered?page.candles:view.entry?.candles??[];
    const analysis=buffered?page.result:view.entry?.result;
    const live=!buffered && view.bar && view.entry && view.bar.time*1000===view.entry.closedAtMs;
    const count=countOverride??Math.max(10,Math.floor((root.clientWidth-90)/15));
    series=live?[...all,view.bar]:all;
    span=chartWindow(series,count,anchor);
    history.hidden=anchor===null;
    older.hidden=anchor===null || (span.start>32 && !page?.error && !page?.busy);
    older.disabled=Boolean(page?.busy||page?.end);
    older.textContent=page?.busy?'加载中…':page?.error?'加载失败 · 重试':page?.end?'历史起点':'加载更早';
    older.title=page?.error??'';
    root.dataset.buffer=String(all.length);
    rows=series.slice(span.start,span.end);
    const display=studio.prepare({view,layers,bars:all,span,history:anchor!==null});
    values=display.values??analysis?.macd.slice(span.start,span.end)??[];
    macdTitle=display.macdTitle;
    canvas.setAttribute('visibility',rows.length?'visible':'hidden');
    const tags=plan(view);
    if(!rows.length){geom=null;clearPointer();studio.paint(null,[]);labels([]);drawAlerts([]);read();return;}
    const groups=options.alerts && anchor===null?groupRules(view.symbol,rules):[];
    const reserve=tags.length?Math.max(168,...tags.map(t=>(t.range?.map(priceText).join(' – ')??'').length*6.3+38)):0;
    geom=layout(root.clientWidth,root.clientHeight,rows,{...layers,extra:display.extra},reserve,
      [...display.limits,...groups.map(g=>g.price),...tags.flatMap(t=>[t.price,...(t.range??[])])]);
    drawAlerts(groups);
    drawGrid();drawStructures(analysis);drawSeries();drawPrice();drawLevels(tags);drawTurns(analysis);
    studio.paint(geom,rows);
    if(client){
      const rect=canvas.getBoundingClientRect();
      hoverX=client.x-rect.left;hoverY=client.y-rect.top;
    }
    read();
  }
  return {draw,dismiss:studio.dismiss,inspectHover:studio.inspectHover,hide(){
    clearPointer();
    studio.hide();
    if(pager.state?.busy)pager.restore({...pager.state,busy:false});
    drag=null;
  },rules:rows=>{
    rules=rows;
    if(current && visible())draw(current,options,true);
  },position:()=>({anchor,countOverride,page:pager.state && {...pager.state,busy:false}}),restore:position=>{
    pager.restore(position.page);
    ({anchor,countOverride}=position);
    clearPointer();drag=null;
    if(current)draw(current,options,true);
  }};
}
