import {shiftTime} from '../../interval.mjs';
import {asOf,num,utc} from './stats.mjs';
import {pointerPrice} from '../hover/model.mjs';

export const legend='本地估算 · 相对强度';
export const band=([a,b])=>num(a)+'–'+num(b)+' USDT';
const distance=n=>(n>0?'+':'')+n.toFixed(2)+'%';
const intensity=n=>num(+n.toPrecision(4));
export function peakLines(column,geom){
  if(!column)return [];
  return [['多仓',column.longPeaks,2],['空仓',column.shortPeaks,3]].flatMap(([name,peaks,key])=>{
    if(!peaks.length)return [name+' · 无有效峰值'];
    return peaks.map(i=>{
      const bin=column.bins[i],[low,high]=bin;
      const clipped=geom.y(high)>geom.main||geom.y(low)<0;
      return name+(peaks.length>1?'并列':'')+'峰值 '+band(bin)+' · '+intensity(bin[key])+'/100'+
        ' · 距标记 '+[low,high].map(n=>distance((n/column.mark-1)*100)).join(' 至 ')+(clipped?' · 视口外':'');
    });
  });
}
export function visibleScores(bin,p){
  const long=p.direction!=='空仓'&&bin[2]>=p.threshold?bin[2]:0;
  const short=p.direction!=='多仓'&&bin[3]>=p.threshold?bin[3]:0;
  return [long,short];
}
export function selectedTime({geom,view,rows},bar,x){
  const begin=bar.time*1000,span=shiftTime(begin,view.interval)-begin;
  const part=(x-9)/geom.step,index=rows.findIndex(r=>r.time===bar.time);
  return begin+Math.min(span-1,Math.max(0,Math.floor((part-index)*span+.001)));
}
export function heatLines(frame,{x,y,bar},heat,p,end){
  const price=pointerPrice(frame.geom,x,y);
  if(price==null||!bar||!heat)return [];
  const time=Math.min(end,selectedTime(frame,bar,x));
  const column=asOf(heat.columns,time,'time');
  if(!column||time-column.time>=300000)return [];
  const bin=column.bins.find(b=>b[0]<=price&&price<b[1]);
  if(!bin)return [];
  const [long,short]=visibleScores(bin,p);
  if(!long&&!short)return [];
  const score=[long?'多仓 '+intensity(long)+'/100':'',short?'空仓 '+intensity(short)+'/100':''].filter(Boolean).join('　');
  return [legend+' · '+score,band(bin)+' · OKX 标记价 '+num(column.mark)+' · '+utc(column.time),
    ...peakLines(column,frame.geom)];
}

// Each column covers the period AFTER the observed mark. Collapse subpixel columns
// using maximum visible intensity instead of stacking them into an opaque stripe.
export function paintHeat(ctx,project,geom,heat,p,end){
  if(!heat)return;
  const pixels=new Map();
  const flush=()=>{
    for(const {x,y,w,h,long,short} of pixels.values()){
      ctx.globalAlpha=(1-p.transparency/100)*(.2+.8*Math.max(long,short)/100);
      ctx.fillStyle=long===short?'#a16af3':long>short?'#f05065':'#139de0';
      ctx.fillRect(x,y,w,h);
    }
    pixels.clear();
  };
  let last;
  for(const col of heat.columns){
    const start=project(col.time),finish=project(Math.min(end,col.time+300000));
    if(start>=geom.right||finish<=9||finish<=start||col.time>end)continue;
    const x=Math.floor(start),right=Math.ceil(finish);
    if(x!==last){flush();last=x;}
    for(const bin of col.bins){
      const y=Math.floor(geom.y(bin[1])),bottom=Math.ceil(geom.y(bin[0]));
      if(y>=geom.main||bottom<0)continue;
      const [long,short]=visibleScores(bin,p);
      if(!long&&!short)continue;
      const old=pixels.get(y);
      if(!old||Math.max(old.long,old.short)<Math.max(long,short))
        pixels.set(y,{x,y,w:Math.max(1,right-x),h:Math.max(1,bottom-y),long,short});
    }
  }
  flush();ctx.globalAlpha=1;
}
