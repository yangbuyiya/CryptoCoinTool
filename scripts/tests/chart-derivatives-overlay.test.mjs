import test from 'node:test';
import assert from 'node:assert/strict';
import {layout} from '../../ui/chart-plot.mjs';
import {intervals,floorTime,shiftTime} from '../../ui/interval.mjs';
import {barAt} from '../../ui/chart/hover/model.mjs';
import {defaults} from '../../ui/chart/derivatives/settings.mjs';
import {heatLines,paintHeat,peakLines,visibleScores,selectedTime} from '../../ui/chart/derivatives/heat.mjs';
import {projection,createOverlay} from '../../ui/chart/derivatives/overlay.mjs';

const T=Date.UTC(2024,1,1),STEP=300000,p=defaults('heatmap');
function frame(interval='15m',count=48,begin=floorTime(T,interval),reserve=0){
  const rows=Array.from({length:count},(_,i)=>({
    time:shiftTime(begin,interval,i)/1000,low:90,high:110,open:98,close:100
  }));
  const geom=layout(562+reserve,282,rows,{},reserve);
  return {view:{source:'okxLast',interval},rows,geom};
}
function column(time=T){
  return {time,mark:100,bins:[[80,81,80,0],[99,100,80,10],[100,101,40,100],[135,136,0,100]],
    longPeaks:[0,1],shortPeaks:[2,3]};
}
function point(f,time,price=100){
  const x=projection(f)(time),y=f.geom.y(price);
  return {x,y,bar:f.rows[barAt(f.geom,f.rows.length,x,y)]};
}

test('projection and pointer time round-trip exact completed timestamps in all nine intervals',()=>{
  assert.equal(Object.keys(intervals).length,9);
  for(const interval of Object.keys(intervals)){
    const f=frame(interval),project=projection(f);
    for(const i of [0,1,15,47]){
      const bar=f.rows[i],start=bar.time*1000;
      const duration=shiftTime(start,interval)-start;
      for(const offset of new Set([0,duration/2,duration-1,Math.min(STEP,duration-1)])){
        const t=start+offset,x=project(t);
        assert.ok(Math.abs(x-(9+(i+offset/duration)*f.geom.step))<1e-9,interval);
        const hit=barAt(f.geom,f.rows.length,x,f.geom.y(100));
        assert.equal(hit,i,interval+' projected bar '+i+' offset '+offset);
        assert.equal(selectedTime(f,f.rows[hit],x),t,interval+' bar '+i+' offset '+offset);
      }
    }
  }
});

test('leap February and March have different time scales within equal-width monthly bars',()=>{
  const f=frame('1M',3),project=projection(f),day=86400000;
  const feb=project(T+14*day),mar=project(Date.UTC(2024,2,15));
  assert.ok(Math.abs((feb-9)/f.geom.step-14/29)<1e-10);
  assert.ok(Math.abs((mar-9)/f.geom.step-1-14/31)<1e-10);
  const finish=Date.UTC(2024,2,1);
  const heat={columns:[column(finish-STEP),column(finish)]};
  const before=heatLines(f,point(f,finish-1),heat,p,finish);
  assert.match(before[1],/02-29 23:55:00 UTC/);
  const after=heatLines(f,point(f,finish+1),heat,p,finish+1);
  assert.match(after[1],/03-01 00:00:00 UTC/);
});

test('fine and coarse charts query only completed 5m columns, leave gaps and respect historical cutoff',()=>{
  const heat={columns:[column(),column(T+2*STEP)]};
  for(const interval of ['1m','5m','15m','30m','1h','4h','1d','1w','1M']){
    const begin=shiftTime(floorTime(T,interval),interval,-1);
    const f=frame(interval,20,begin,100);
    const lines=(t,cutoff=T+3*STEP)=>heatLines(f,point(f,t),heat,p,cutoff);
    assert.deepEqual(lines(T-1),[],interval);
    assert.match(lines(T+1)[1],/02-01 00:00:00 UTC/,interval);
    assert.match(lines(T+STEP-1)[1],/02-01 00:00:00 UTC/,interval);
    assert.deepEqual(lines(T+STEP+1),[],interval);
    assert.match(lines(T+2*STEP+1)[1],/02-01 00:10:00 UTC/,interval);
    assert.deepEqual(lines(T+2*STEP+1,T+2*STEP-1),[],interval);
    assert.match(lines(T+2*STEP+1,T+2*STEP)[1],/02-01 00:10:00 UTC/,interval);
    assert.deepEqual(lines(T+3*STEP+1),[],interval);
  }
});

test('fractional CSS pixels at an exact candle boundary select the new column',()=>{
  const f=frame('5m'),time=T+15*STEP;
  const heat={columns:[column(time-STEP),column(time)]};
  const at=heatLines(f,point(f,time),heat,p,time+1);
  const before=heatLines(f,point(f,time-1),heat,p,time+1);
  assert.match(before[1],/02-01 01:10:00 UTC/);
  assert.match(at[1],/02-01 01:15:00 UTC/);
});

test('hit testing uses half-open price bands and respects visible scores without renormalization',()=>{
  const f=frame(),col=column(),heat={columns:[col]},before=structuredClone(heat);
  const read=(price,filter={})=>heatLines(f,point(f,T+1,price),heat,{...p,...filter},T+STEP);
  assert.match(read(100)[0],/本地估算 · 相对强度.*多仓 40\/100.*空仓 100\/100/);
  assert.match(read(100)[1],/100–101 USDT.*OKX 标记价 100/);
  assert.match(read(99.9)[0],/多仓 80\/100.*空仓 10\/100/);
  assert.deepEqual(read(101),[]);
  assert.deepEqual(read(99.5,{threshold:81}),[]);
  assert.deepEqual(read(99.5,{threshold:11,direction:'空仓'}),[]);
  assert.deepEqual(visibleScores(col.bins[2],{...p,direction:'多仓',threshold:40}),[40,0]);
  const pt=point(f,T+1);
  for(const invalid of [{bar:null},{x:f.geom.right},{y:f.geom.main},{y:NaN}]){
    assert.deepEqual(heatLines(f,{...pt,...invalid},heat,p,T+STEP),[]);
  }
  assert.deepEqual(heat,before);
});

test('tied peaks keep signed distances to both edges, clipped labels and missing sides',()=>{
  const {geom}=frame(),col=column();
  const lines=peakLines(col,geom);
  assert.equal(lines.length,4);
  assert.match(lines[0],/多仓并列峰值.*80\/100.*-20.00% 至 -19.00%.*视口外/);
  assert.doesNotMatch(lines[1],/视口外/);
  assert.match(lines[2],/空仓并列峰值.*0.00% 至 \+1.00%/);
  assert.match(lines[3],/空仓并列峰值.*\+35.00% 至 \+36.00%.*视口外/);
  assert.match(peakLines({...col,shortPeaks:[]},geom).at(-1),/空仓.*无有效峰值/);
  assert.deepEqual(peakLines(null,geom),[]);
});

function drawing(){
  const rects=[],dots=[];
  return {
    rects,dots,beginPath(){},rect(){},clip(){},scale(){},stroke(){},fill(){},
    arc(x,y){dots.push({x,y});},
    fillRect(x,y,w,h){rects.push({x,y,w,h,alpha:this.globalAlpha,color:this.fillStyle});}
  };
}

test('subpixel monthly heat cells render once at strongest intensity without losing point queries',()=>{
  const f=frame('1M'),project=projection(f),ctx=drawing();
  const heat={columns:[30,90,45].map((score,i)=>({
    time:T+i*STEP,mark:100,bins:[[99,101,score,0]],longPeaks:[0],shortPeaks:[]
  }))};
  const before=structuredClone(heat),end=T+3*STEP;
  paintHeat(ctx,project,f.geom,heat,p,end);
  assert.equal(ctx.rects.length,1);
  assert.ok(ctx.rects[0].w>=1&&ctx.rects[0].h>=1);
  assert.ok(Math.abs(ctx.rects[0].alpha-.35*(.2+.8*.9))<1e-10);
  assert.equal(ctx.globalAlpha,1);
  for(const [i,score] of [30,90,45].entries()){
    const lines=heatLines(f,point(f,T+i*STEP+1),heat,p,end);
    assert.ok(lines[0].includes('多仓 '+score+'/100'));
  }
  const hidden=drawing();
  paintHeat(hidden,project,f.geom,heat,{...p,direction:'空仓'},end);
  assert.deepEqual(hidden.rects,[]);
  assert.deepEqual(heat,before);
});

test('plot gaps do not stretch a five-minute interval across missing candles',()=>{
  const f=frame('5m',2);
  f.rows[1].time+=STEP/1000;
  const x=projection(f)(T+STEP/2);
  assert.ok(Math.abs(x-(9+f.geom.step/2))<1e-9);
  assert.equal(selectedTime(f,f.rows[0],x),T+STEP/2);
  const ctx=drawing();
  paintHeat(ctx,projection(f),f.geom,{columns:[column(T+STEP)]},p,T+2*STEP);
  assert.equal(ctx.rects.length,0);
});

function overlayStub(t){
  const ctx=drawing(),canvases=[];
  const prior={document:globalThis.document,window:globalThis.window};
  t.after(()=>{
    for(const [k,v] of Object.entries(prior)){
      if(v===undefined)delete globalThis[k];else globalThis[k]=v;
    }
  });
  globalThis.window={devicePixelRatio:2};
  globalThis.document={createElement(name){
    assert.equal(name,'canvas');
    return {style:{},setAttribute(){},getContext:()=>ctx,remove(){this.removed=true;}};
  }};
  const overlay=createOverlay({prepend:canvas=>canvases.push(canvas)});
  return {ctx,overlay,canvases};
}

test('dense event markers remain queryable in CSS pixels while charts allocate and release one canvas',t=>{
  const {ctx,overlay,canvases}=overlayStub(t);
  const f=frame('1m',10,T,112),ts=T+75_000;
  const rows=['long','short','unknown'].map((side,i)=>({ts,price:100,side,size:i+1}));
  overlay.draw(f,null,p,[],T+2*STEP);
  assert.equal(canvases.length,0);
  overlay.draw(f,{columns:[column()]},p,rows,T+2*STEP);
  assert.equal(canvases[0].width,Math.ceil(f.geom.width*2));
  assert.equal(ctx.dots.length,3);
  const {x,y}=point(f,ts);
  const hover=overlay.hover(x,y);
  assert.match(hover[0],/OKX 公开爆仓样本 · 3 条/);
  assert.match(hover[1],/多仓 1 张.*报告价 100 USDT/);
  assert.match(hover[2],/空仓 2 张/);
  assert.match(hover[3],/未知 3 张/);
  assert.deepEqual(overlay.hover(x+7,y),[]);
  overlay.draw(f,{columns:[column()]},p,[],T+2*STEP);
  assert.deepEqual(overlay.hover(x,y),[]);
  assert.equal(canvases.length,1);
  overlay.draw(f,null,p,[],T+2*STEP);
  assert.ok(canvases[0].removed);
});

test('events outside the chart, in a missing candle, beyond cutoff or outside prices never pile up',t=>{
  const {ctx,overlay}=overlayStub(t);
  const f=frame('5m',2);
  f.rows[1].time+=STEP/1000;
  const project=projection(f);
  const valid={ts:T+2*STEP,price:100,size:5,side:'long'};
  const invalid=[T-1,T+STEP,T+2*STEP-1,T+3*STEP,T+4*STEP];
  for(const time of invalid)assert.equal(project(time,true),null);
  const events=[valid,...invalid.map(ts=>({...valid,ts})),{...valid,price:900}];
  overlay.draw(f,null,p,events,T+5*STEP);
  assert.equal(ctx.dots.length,1);
  const x=project(valid.ts),y=f.geom.y(valid.price);
  assert.equal(overlay.hover(x,y).length,2);
  overlay.draw(f,null,p,events,valid.ts-1);
  assert.equal(ctx.dots.length,1);
  assert.deepEqual(overlay.hover(x,y),[]);
  overlay.clear();
});
