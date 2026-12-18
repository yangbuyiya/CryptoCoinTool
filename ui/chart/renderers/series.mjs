const colors={support:'var(--down)',resistance:'var(--up)',upper:'var(--up)',lower:'var(--down)',middle:'var(--slow)',pivot:'var(--fast)',k:'var(--fast)',d:'var(--slow)',j:'#b87fee'};
const dash={swing:'',channel:'5 3',zone:'2 2',trend:'9 3 2 3',pivot:'6 5'};
const names={support:'撑',resistance:'压',supportInner:'内撑',resistanceInner:'内压',lower:'下轨',upper:'上轨',middle:'中轨',pivot:'P'};
const stamp=time=>new Date(time*1000).toISOString().slice(0,16).replace('T',' ');
const fmt=value=>Number.isFinite(value)?String(Number(value.toPrecision(7))):'—';
// Allow nearby rails to fit without compressing candles around a remote level.
export function priceLimits(active,{bars,span}){
  if(!active.length||!bars.length)return [];
  const rows=bars.slice(span.start,span.end);
  if(!rows.length)return [];
  const lo=Math.min(...rows.map(b=>b.low)),hi=Math.max(...rows.map(b=>b.high));
  const margin=(hi-lo||hi*.01)*.65;
  let low=lo,high=hi;
  for(const {item:{spec},output} of active){
    if(!output||spec.legacy||spec.pane||spec.viewport)continue;
    for(const [key,line] of Object.entries(output.series)){
      if(key==='direction')continue;
      for(let i=span.start;i<span.end;i++){
        const value=line[i];
        if(value==null||value<lo-margin||value>hi+margin)continue;
        low=Math.min(low,value);high=Math.max(high,value);
      }
    }
  }
  return [low,high];
}
export function linePath(values,x,y,step=false){
  let d='',start=true;
  for(const [i,value] of values.entries()){
    if(!Number.isFinite(value)){start=true;continue;}
    const px=x(i),py=y(value).toFixed(2);
    d+=start?'M'+px+' '+py+'h0.1':step?'H'+px+'V'+py:'L'+px+' '+py;
    start=false;
  }
  return d;
}
export function readValues(rows,index,unit,bars){
  const parts=[];
  for(const {item:{spec,params},output,error} of rows){
    if(spec.pane||spec.legacy)continue;
    const title=spec.name+(params.period?'('+params.period+')':'');
    if(!output){parts.push(title+' '+(error||'计算中'));continue;}
    if(spec.viewport){
      const bin=output.profile[output.poc];
      parts.push('VPVR '+params.bins+' 档 · 估算 '+(bin?'最大量 '+fmt(bin.volume)+' '+unit+' @ '+fmt(bin.low)+'–'+fmt(bin.high):'—'));continue;
    }
    if(index>=bars.length){parts.push(title+' 待收盘');continue;}
    const entries=Object.entries(output.series).filter(([,line])=>line[index]!=null);
    const labels=entries.map(([k,line])=>{
      if(k==='direction')return line[index]>0?'多':'空';
      return (names[k]||'')+fmt(line[index]);
    });
    parts.push(title+' '+(labels.join(' ')||output.reason||'无有效值'));
  }
  return parts;
}
export function describeLevels(rows,index,bars){
  if(index>=bars.length)return [];
  const info=[];
  for(const {item:{spec},output} of rows){
    if(spec.group!=='撑压线'||!output)continue;
    for(const side of ['support','resistance']){
      const line=output.series[side];
      if(line?.[index]==null)continue;
      let start=index,end=index;
      while(start>0&&line[start-1]===line[index])start--;
      while(end+1<bars.length&&line[end+1]===line[index])end++;
      const inner=output.series[side+'Inner']?.[index];
      const point=output.anchors?.findLast(a=>a.side===side&&a.confirmed<=bars[index].time&&
        (spec.id!=='swing'||a.price===line[index])&&
        (spec.id!=='zone'||(a.price>=Math.min(inner,line[index])&&a.price<=Math.max(inner,line[index]))));
      if(spec.id==='trend'&&point){
        while(start>0&&line[start-1]!=null&&bars[start].time>point.confirmed)start--;
        const next=output.anchors.find(a=>a.side===side&&a.confirmed>bars[index].time);
        while(end+1<bars.length&&line[end+1]!=null&&bars[end+1].time!==next?.confirmed)end++;
      }
      info.push(spec.name+' '+names[side]+' '+fmt(line[index])+
        (point?' · 拐点 '+stamp(point.time)+' · 确认 K 线 '+stamp(point.confirmed):'')+
        ' · 该值生效于 '+stamp(bars[start].time)+' 这根收盘'+(end+1<bars.length?' · 变更于 '+stamp(bars[end+1].time)+' 这根收盘':''));
    }
  }
  return info;
}
function drawZone(group,svg,series,geom){
  for(const side of ['support','resistance']){
    const outer=series[side],inner=series[side+'Inner'];
    if(!inner||!outer)continue;
    let d='';
    for(let i=0;i<outer.length;i++){
      if(outer[i]==null||inner[i]==null)continue;
      const y=geom.y(outer[i]),height=geom.y(inner[i])-y;
      d+='M'+(geom.x(i)-geom.step/2)+' '+y+'h'+(geom.step+.5)+'v'+(height||1)+'h-'+(geom.step+.5)+'Z';
    }
    if(d)svg(group,'path',{d,fill:colors[side],opacity:.18});
  }
}
export function drawMain(group,svg,row,geom,span){
  const {output,item:{spec}}=row,{x,y,right,reserve}=geom;
  if(spec.viewport){
    const max=Math.max(...output.profile.map(b=>b.volume),1e-15);
    for(const [i,bin] of output.profile.entries()){
      const width=bin.volume/max*(right-reserve)*.24;
      svg(group,'rect',{x:right-reserve-width,y:y(bin.high),width,height:Math.max(1,y(bin.low)-y(bin.high)-.5),
        fill:i===output.poc?'var(--slow)':'var(--fast)',opacity:i===output.poc?.55:.21});
    }
    return;
  }
  const sliced=Object.fromEntries(Object.entries(output.series).map(([key,line])=>[key,line.slice(span.start,span.end)]));
  if(spec.id==='zone')drawZone(group,svg,sliced,geom);
  for(const [key,values] of Object.entries(sliced)){
    if(key==='direction'||key.endsWith('Inner'))continue;
    const d=linePath(values,x,y,['swing','zone','channel','pivot'].includes(spec.id));
    if(!d)continue;
    svg(group,'path',{d,'data-line':key,fill:'none',stroke:colors[key]||spec.color,
      'stroke-width':spec.id==='supertrend'?2.1:1.35,'stroke-dasharray':dash[spec.id]||'none','stroke-linecap':'round'});
  }
}
