import {priceText} from '../../trend-view.mjs';
import {anchorPosition,retrace} from './model.mjs';

function handle(svg,group,point,key){
  svg(group,'circle',{cx:point.x,cy:point.y,r:4,fill:'var(--raised)',stroke:'var(--link)',
    'stroke-width':1.75,'data-anchor':key});
}

export function renderDrawings(svg,layer,frame,lines,draft){
  layer.replaceChildren();
  if(!frame)return;
  const {geom:g}=frame;
  const edge=g.right-g.reserve;
  const labels=[];
  function line(item,preview=false){
    const a=anchorPosition(frame,item.start);
    const b=anchorPosition(frame,item.end);
    const left=Math.min(a.x,b.x);
    if(left>edge||Math.max(a.x,b.x)<8)return;
    const group=svg(layer,'g',preview?{opacity:.65}:{'data-fib':item.id});
    svg(group,'path',{d:'M'+a.x+' '+a.y+'L'+b.x+' '+b.y,stroke:'var(--muted)','stroke-dasharray':'3 3'});
    for(const p of item.ratios){
      const price=retrace(item,p), y=g.y(price);
      if(y<=0||y>=g.main)continue;
      const stroke=p===50?'var(--slow)':p===0||p===100?'var(--muted)':'var(--link)';
      svg(group,'path',{d:'M'+Math.max(8,left)+' '+y+'H'+edge,stroke,opacity:.7,
        'data-ratio':p,'data-price':price});
      // Never consume the price axis or cover the original clickable tags.
      const value=p+'%  '+priceText(price), width=value.length*6.1+8;
      const at=Math.max(10,Math.min(g.main-4,y-3));
      if(edge<width+10||labels.some(ty=>Math.abs(at-ty)<13))continue;
      labels.push(at);
      svg(group,'rect',{x:edge-width-2,y:at-10,width,height:12,rx:2,fill:'var(--raised)',opacity:.87});
      svg(group,'text',{x:edge-6,y:at,fill:stroke,'text-anchor':'end'}).textContent=value;
    }
    handle(svg,group,a,'start');
    handle(svg,group,b,'end');
  }
  for(const item of lines)if(!item.hidden)line(item);
  if(draft?.start){
    if(draft.end)line(draft,true);
    else handle(svg,layer,anchorPosition(frame,draft.start),'start');
  }
}
