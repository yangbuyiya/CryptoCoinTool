// Only rectangles enter placement, never account labels or their values.
export function bounds(root){
  const frame=root.getBoundingClientRect();
  return Array.from(root.querySelectorAll('.chart-alerts > *, .chart-levels > *, .account-chart-layer button, .account-chart-positions > *, #chart-older, #chart-signal'))
    .filter(node=>!node.hidden).map(node=>{
      const r=node.getBoundingClientRect();
      return {left:r.left-frame.left-4,right:r.right-frame.left+4,top:r.top-frame.top-4,bottom:r.bottom-frame.top+4};
    });
}

export function placeCard(geom,x,y,width,height,obstacles){
  const edge=geom.right-geom.reserve;
  const right=geom.right-width-6,bottom=geom.bottom-height-5;
  const nearRight=Math.min(right,Math.max(6,edge-width-6));
  const lefts=x<edge/2?[nearRight,right,6]:[6,nearRight,right];
  const tops=[5,bottom];
  for(const rect of obstacles)tops.push(rect.top-height,rect.bottom);
  let best;
  for(const left of lefts){
    for(const top of tops){
      if(top<4||top>bottom)continue;
      let cost=x>=left-13&&x<=left+width+13&&y>=top-13&&y<=top+height+13?1e7:0;
      for(const r of obstacles){
        const dx=Math.min(left+width,r.right)-Math.max(left,r.left);
        const dy=Math.min(top+height,r.bottom)-Math.max(top,r.top);
        if(dx>0&&dy>0)cost+=dx*dy;
      }
      if(!cost)return {top,left};
      if(!best||cost<best.cost)best={cost,left,top};
    }
  }
  return best||{left:6,top:5};
}
