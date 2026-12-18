export const sides={long:'多仓',short:'空仓',unknown:'未知'};
const day=86400000;
const valid=row=>Number.isSafeInteger(row?.ts)&&row.ts>0&&Number.isFinite(row.price)&&row.price>0&&
  Number.isFinite(row.size)&&row.size>0&&Object.hasOwn(sides,row.side);

// Deduplicate retransmitted frames, never coalesce identical fills inside one frame.
export function eventBook(cap=20000){
  let rows=[],intervals=[],cut=0,connected=false;
  const seen=new Map();
  function trim(now){
    const start=now-day;
    while(intervals[0]?.end<start)intervals.shift();
    if(intervals.length>256)cut=Math.max(cut,intervals.splice(0,intervals.length-256).at(-1).end);
    let first=0;
    while(rows[first]?.ts<start)first++;
    if(rows.length-first>cap){
      first=rows.length-cap;cut=Math.max(cut,rows[first-1].ts);
    }
    if(first)rows.splice(0,first);
    for(const [id,when] of seen){
      if(now-when<10000&&seen.size<=2048)break;
      seen.delete(id);
    }
  }
  function push({state,frameId,rows:batch=[]},now){
    if(state==='live'&&!connected)intervals.push({start:now,end:Infinity});
    if(state!=='live'&&connected)intervals.at(-1).end=now;
    connected=state==='live';
    trim(now);
    if(!batch.length||frameId&&seen.has(frameId))return;
    if(frameId)seen.set(frameId,now);
    rows=rows.concat(batch.filter(r=>valid(r)&&r.ts>=now-day&&r.ts<=now+60000)).sort((a,b)=>a.ts-b.ts);
    trim(now);
  }
  function coverage(start,end){
    const spans=intervals.map(r=>[Math.max(start,r.start,cut),Math.min(end,r.end)]).filter(([a,b])=>a<=b);
    return {spans,truncated:cut>=start&&cut>0,gaps:spans.length!==1||spans[0][0]>start||spans[0][1]<end};
  }
  const sample=(end,{minutes=1440,minimum=0,direction='全部'})=>
    rows.filter(r=>r.ts<=end&&r.ts>end-minutes*60000&&r.size>=minimum&&
      (direction==='全部'||sides[r.side]===direction));
  return {push,trim,coverage,sample,recent:(end,params)=>sample(end,params).slice(-params.limit).reverse()};
}
export function distribution(rows,count){
  if(!rows.length)return {bins:[],peaks:{long:[],short:[]}};
  const values=rows.map(r=>r.price),lo=Math.min(...values),hi=Math.max(...values);
  if(lo===hi)count=1;
  const width=(hi-lo)/count;
  const bins=Array.from({length:count},(_,i)=>({
    low:lo+width*i,high:i===count-1?hi:lo+width*(i+1),
    long:{size:0,count:0},short:{size:0,count:0},unknown:{size:0,count:0}
  }));
  for(const row of rows){
    let i=width?Math.min(count-1,Math.floor((row.price-lo)/width)):0;
    // Resolve floating point error at exact interior boundaries.
    if(i<count-1&&row.price>=bins[i].high)i++;
    if(i>0&&row.price<bins[i].low)i--;
    const side=bins[i][row.side];side.count++;side.size+=row.size;
  }
  const peak=side=>{
    const max=Math.max(...bins.map(b=>b[side].size));
    return max?bins.filter(b=>Math.abs(b[side].size-max)<=max*1e-12):[];
  };
  return {bins,peaks:{long:peak('long'),short:peak('short')}};
}
