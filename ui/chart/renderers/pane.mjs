import {linePath} from './series.mjs';
export function paneRenderer({group,svg,label,geom,span,row}){
  const {main,vol,extra,right,x}=geom,top=main+vol;
  const {spec,params}=row.item;
  const title=spec.name+' '+Object.values(params).join(' ');
  const lines=Object.entries(row.output?.series||{}).map(([key,line])=>[key,line.slice(span.start,span.end)]);
  const points=lines.flatMap(([,v])=>v.filter(Number.isFinite));
  const lo=Math.min(0,...points),hi=Math.max(spec.id==='atr'?1e-15:100,...points);
  const y=p=>top+extra-3-(p-lo)/(hi-lo)*(extra-20);
  svg(group,'path',{d:'M0 '+(top+extra)+'H'+right,stroke:'var(--edge)'});
  for(const p of [lo,hi])label(group,right+5,y(p)+(p===lo?0:3),Number(p.toPrecision(4)));
  if(spec.id==='rsi')for(const p of [params.lower,params.upper]){
    svg(group,'path',{d:'M0 '+y(p)+'H'+right,stroke:'var(--muted)','stroke-dasharray':'3 4',opacity:.7});
  }
  label(group,10,top+12,title,'var(--text)');
  const readouts=lines.map(([key,line],i)=>{
    const stroke=['var(--fast)','var(--slow)','#ae77ff'][i],d=linePath(line,x,y);
    if(d)svg(group,'path',{d,fill:'none',stroke,'stroke-width':1.2});
    return {key:key==='value'?'':key.toUpperCase()+' ',line,node:label(group,136+i*106,top+12,'',stroke)};
  });
  const reason=label(group,145,top+12,'','var(--muted)');
  return index=>{
    const available=readouts.some(r=>r.line[index]!=null);
    reason.textContent=available?'':row.error||row.output?.reason||(row.output?'—':'计算中');
    for(const {key,line,node} of readouts)node.textContent=line[index]==null?'':key+Number(line[index].toPrecision(6));
  };
}
