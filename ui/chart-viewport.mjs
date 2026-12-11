// Adapted from Trend Workbench d93677c chart-viewport.ts (Apache-2.0).
// Copyright 2026 DeFi狙击手. TICK uses one array including the forming candle.
export function chartWindow(bars,count,anchor){
  let left=0,right=bars.length;
  if(anchor==null)left=right;
  while(left<right){
    const middle=(left+right)>>>1;
    if(bars[middle].time<=anchor)left=middle+1;
    else right=middle;
  }
  const end=Math.min(bars.length,Math.max(count,left));
  return {start:Math.max(0,end-count),end,back:bars.length-end};
}
export function zoomAt({start,end},factor,fraction,length){
  const count=Math.max(1,Math.min(length,240,Math.max(10,Math.round((end-start)*factor))));
  const next=Math.round(start+(end-start-count)*Math.min(1,Math.max(0,fraction)))+count;
  return {count,end:Math.min(length,Math.max(count,next))};
}
