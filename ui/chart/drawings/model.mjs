import {floorTime,shiftTime} from '../../interval.mjs';

export const ratios=Object.freeze([0,23.6,38.2,50,61.8,78.6,100]);

export function retrace({start,end},percent){
  return end.price-(end.price-start.price)*percent/100;
}

export function validPoint(point){
  return Number.isSafeInteger(point?.time)&&point.time>=0&&point.time<=253402300799&&
    Number.isFinite(point.price)&&point.price>0;
}

export function validLevels(values){
  return Array.isArray(values)&&values.length>0&&values.length<=16&&
    values.every(v=>Number.isFinite(v)&&v>=0&&v<=100)&&new Set(values).size===values.length;
}

export function complete(line){
  return validPoint(line?.start)&&validPoint(line?.end)&&line.start.price!==line.end.price;
}

export function readLines(data){
  const invalid=()=>{throw Error('画线记录损坏，已保留原件');};
  if(!data||typeof data!=='object'||Array.isArray(data))invalid();
  const result=new Map();
  for(const [market,items] of Object.entries(data)){
    const ids=new Set();
    if(!market||!Array.isArray(items))invalid();
    for(const line of items){
      if(!complete(line)||!validLevels(line.ratios)||typeof line.hidden!=='boolean'||
        typeof line.id!=='string'||!line.id||ids.has(line.id))invalid();
      ids.add(line.id);
    }
    result.set(market,items);
  }
  return result;
}

// Store seconds, never the current bar index. The month below is a calendar
// interval, so preserve its actual length when projecting a shorter timeframe.
export function anchorPosition({geom,view,rows},point){
  const ms=point.time*1000, interval=view.interval;
  const open=floorTime(ms,interval), next=shiftTime(open,interval);
  const first=rows[0].time*1000;
  let index=(open-first)/(next-open);
  if(interval==='1M'){
    const a=new Date(first),b=new Date(open);
    index=(b.getUTCFullYear()-a.getUTCFullYear())*12+b.getUTCMonth()-a.getUTCMonth();
  }
  return {x:geom.x(index+(ms-open)/(next-open)),y:geom.y(point.price)};
}

export function pickPoint({geom:g,rows},x,y){
  if(x<8||x>g.right-g.reserve||y<1||y>=g.main||!rows.length)return null;
  const i=Math.max(0,Math.min(rows.length-1,Math.round((x-g.x(0))/g.step)));
  const top=g.y(g.high), bottom=g.y(g.high-g.range);
  const price=g.high-g.range*(y-top)/(bottom-top);
  const point={time:rows[i].time,price};
  return validPoint(point)?point:null;
}

export function hitAnchor(frame,lines,x,y){
  let distance=8,nearest;
  for(const line of lines){
    if(line.hidden)continue;
    for(const key of ['start','end']){
      const pos=anchorPosition(frame,line[key]);
      const d=Math.hypot(x-pos.x,y-pos.y);
      if(d<=distance&&pos.x>=8&&pos.x<=frame.geom.right-frame.geom.reserve&&pos.y>0&&pos.y<frame.geom.main){
        distance=d;
        nearest={line,key};
      }
    }
  }
  return nearest;
}
