import {shiftTime} from '../../interval.mjs';
import {sides} from './events.mjs';
import {paintHeat} from './heat.mjs';
import {num,utc} from './stats.mjs';

export function projection({rows,view,geom}){
  const boundaries=rows.map(b=>b.time*1000);
  boundaries.push(shiftTime(boundaries.at(-1),view.interval));
  return (time,strict=false)=>{
    if(time<boundaries[0])return strict?null:9;
    if(time>=boundaries.at(-1))return strict?null:9+rows.length*geom.step;
    let l=0,r=rows.length;
    while(l<r-1){
      const i=(l+r)>>1;
      if(boundaries[i]<=time)l=i;else r=i;
    }
    const close=shiftTime(boundaries[l],view.interval);
    if(time>=close)return strict?null:9+(l+1)*geom.step;
    return 9+(l+(time-boundaries[l])/(close-boundaries[l]))*geom.step;
  };
}
export const eventText=r=>sides[r.side]+' '+num(r.size)+' 张 · 报告价 '+num(r.price)+' USDT · '+utc(r.ts);
export function createOverlay(root){
  let canvas,hits=[];
  function clear(){
    canvas?.remove();canvas=null;hits=[];
  }
  function draw(frame,heat,p,events,end){
    if(!heat&&!events.length){clear();return;}
    if(!canvas){
      canvas=document.createElement('canvas');
      canvas.className='contract-map';canvas.setAttribute('aria-hidden','true');root.prepend(canvas);
    }
    const {geom,rows}=frame,scale=Math.min(window.devicePixelRatio||1,3);
    canvas.width=Math.ceil(geom.width*scale);canvas.height=Math.ceil(geom.main*scale);
    canvas.style.height=geom.main+'px';
    const ctx=canvas.getContext('2d');
    ctx.scale(scale,scale);
    ctx.beginPath();ctx.rect(9,0,rows.length*geom.step,geom.main);ctx.clip();
    const project=projection(frame);
    paintHeat(ctx,project,geom,heat,p,end);
    hits=[];
    for(const row of events){
      const x=project(row.ts,true),y=geom.y(row.price);
      if(x==null||row.ts>end||x<9||x>geom.right-geom.reserve||y<0||y>geom.main)continue;
      hits.push({x,y,row});
      ctx.beginPath();ctx.arc(x,y,4,0,Math.PI*2);
      ctx.fillStyle={long:'#e55167',short:'#108fc2',unknown:'#978460'}[row.side];
      ctx.fill();ctx.strokeStyle='#fff';ctx.stroke();
    }
  }
  function hover(x,y){
    const near=hits.filter(h=>Math.hypot(h.x-x,h.y-y)<=6);
    return near.length?['OKX 公开爆仓样本 · '+near.length+' 条',...near.map(h=>eventText(h.row))]:[];
  }
  return {draw,hover,clear};
}
