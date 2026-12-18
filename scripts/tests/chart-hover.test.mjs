import test from 'node:test';
import assert from 'node:assert/strict';
import {layout} from '../../ui/chart-plot.mjs';
import {registry} from '../../ui/chart/indicators/registry.mjs';
import {barAt,barSummary,pointerPrice,formatPointer} from '../../ui/chart/hover/model.mjs';
import {indexLevels} from '../../ui/chart/hover/levels.mjs';
import {placeCard} from '../../ui/chart/hover/layout.mjs';
import {details} from '../../ui/chart/hover/card.mjs';
import {drawProfile} from '../../ui/chart/renderers/profile.mjs';

const bar={time:1704067200,open:100,high:108,low:98,close:105,volume:120};
const view={source:'spot',symbol:'BTCUSDT',interval:'1h'};
const geom=layout(800,360,Array(24).fill(bar),{volume:true,macd:true},168);

test('one candle, two pointer prices, blank margin, subplots and invalid axes',()=>{
  const g=geom,x=g.x(8);
  for(const price of [98,105]){
    assert.equal(barAt(g,24,x,g.y(price)),8);
    assert.equal(pointerPrice(g,x,g.y(price)),price);
  }
  assert.equal(barAt(g,24,g.right-12,g.y(100)),null);
  assert.equal(pointerPrice(g,g.right-12,g.y(100)),100);
  assert.equal(barAt(g,24,x,g.main+3),8);
  for(const [px,py] of [[g.right,0],[x,-1],[x,g.main],[x,g.bottom],[null,1],[10,NaN]]){
    assert.equal(pointerPrice(g,px,py),null);
  }
  assert.equal(pointerPrice({...g,y:()=>10},x,35),null);
  assert.equal(pointerPrice({...g,range:NaN},x,35),null);
  assert.equal(barAt(g,24,x,g.bottom),null);
});

test('displayed price reprojects to within a CSS pixel at all zooms, including tiny or flat bars',()=>{
  for(const [low,high] of [[100,100],[.00000001,.000000011],[1e-21,2e-21],[100000,100000.000001],[2,100000]]){
    for(const scale of [1,1.25,2]){
      const g=layout(800*scale,345*scale,[{low,high}],{});
      for(const y of [0,15,g.main/3,g.main-1]){
        const p=pointerPrice(g,100,y),shown=Number(formatPointer(g,p,'1.0000'));
        if(p!==0)assert.notEqual(shown,0);
        assert.ok(Math.abs(g.y(shown)-y)<=1,[low,high,y,shown]);
      }
    }
  }
});

test('open-based summary, units, live and pending close, unavailable fields',()=>{
  assert.equal(barSummary(view,null),null);
  const s=barSummary(view,bar);
  assert.equal(s.time,'2024-01-01 00:00 UTC');
  assert.equal(s.market,'Binance 现货 · 最新价');
  assert.deepEqual([s.change,s.ratio,s.amplitude,s.volume,s.status,s.closeLabel],['+5','+5%','10%','120 BTC','已收盘','收']);
  assert.equal(barSummary({...view,symbol:'BTC-USDT'},bar).market,'OKX 现货 · 最新价');
  const live=barSummary({...view,bar,source:'okxLast'},bar);
  assert.deepEqual([live.volume,live.status,live.closeLabel],['120 张','形成中','当前']);
  const pending={...bar,closed:true,volume:null};
  const mark=barSummary({...view,bar:pending,source:'okxMark'},pending);
  assert.deepEqual([mark.volume,mark.status,mark.market],['无成交量','待确认','OKX 永续 · 标记价']);
  const missing=barSummary(view,{open:0,close:Infinity,low:null,high:1,volume:null});
  for(const key of ['time','low','close','change','ratio','amplitude','volume'])assert.equal(missing[key],'—');
  const zero=barSummary(view,{...bar,open:0});
  assert.equal(zero.change,'+105');assert.equal(zero.ratio,'—');assert.equal(zero.amplitude,'—');
});

const line=(id,series)=>({item:{spec:registry.get(id)},output:{series}});
const span={start:1,end:6};

test('slanted pressure interpolates only between visible, confirmed and adjacent points',()=>{
  const g=geom,x=g.x;
  const read=indexLevels([line('trend',{resistance:[108,null,104,106,null,103,101]})],g,span);
  assert.equal(read(x(0),g.y(108)).length,0);
  assert.equal(read((x(1)+x(2))/2,g.y(105))[0].text,'105');
  assert.equal(read((x(2)+x(3))/2,g.y(106)).length,0);
  assert.equal(read(x(4)+1,g.y(103)).length,0);
  assert.equal(read(x(2),g.y(106)+4).length,1);
  assert.equal(read(x(2),g.y(106)+4.01).length,0);
  assert.equal(read(x(4),g.main).length,0);
});

test('step changes do not interpolate, zone bounds and pivot ties retain all values in details',()=>{
  const g=geom,x=g.x;
  const active=[
    line('pivot',{pivot:[0,105,105,105]}),line('zone',{support:[0,104,104,104],supportInner:[0,106,106,106]}),
    line('channel',{support:[0,105,101,101]}),line('swing',{resistance:[0,105,105,null]}),
  ];
  const read=indexLevels(active,g,span);
  const hits=read(x(0)+2,g.y(105));
  assert.deepEqual(hits.map(h=>h.id),['swing','channel','zone','pivot']);
  assert.equal(hits[2].text,'104 – 106');
  assert.equal(read(x(1)-.1,g.y(105)).some(h=>h.id==='channel'),true);
  assert.equal(read(x(1),g.y(105)).some(h=>h.id==='channel'),false);
  assert.equal(read(x(1),g.y(103)).length,0);
  assert.equal(read(x(1),g.y(101))[0].id,'channel');
  assert.equal(read(x(1)+2,g.y(105)+3)[0].id,'zone');
  assert.equal(read(x(1)+2,g.y(105)).some(h=>h.id==='swing'),false);
  assert.equal(read(7,g.y(105)).length,0);
  const all=details({price:'105.01',hits,extra:['本地估算'],summary:barSummary(view,bar)});
  assert.match(all[0],/105.01/);assert.match(all[4],/昨日枢轴位/);assert.equal(all.at(-1),'本地估算');
});

test('same VPVR band can switch between the single card and the standalone SVG',()=>{
  const nodes=[];
  const svg=(_,tag,attrs)=>{
    const n={tag,attrs,remove(){this.removed=true;},setAttribute(k,v){attrs[k]=v;}};
    nodes.push(n);return n;
  };
  const read=drawProfile(null,svg,{profile:[{low:98,high:108,volume:120}],poc:0},geom,'BTC');
  const x=geom.right-geom.reserve-1,y=geom.y(101);
  const tip=()=>nodes.find(n=>n.tag==='g'&&!n.removed);
  const shared=read(x,y,true);
  assert.match(shared.volume,/120 BTC.*100.00%/);
  assert.equal(read(x,y+1,true),shared);assert.equal(tip(),undefined);
  read(x,y,false);assert.ok(tip());
  read(x,y,true);assert.equal(tip(),undefined);
  assert.equal(read(),undefined);
});

test('normal and focus card stays inside available viewport, avoids cursor and reserved labels',()=>{
  for(const width of [800,1220]){
    const g=layout(width,350,Array(20).fill(bar),{},168);
    const edge=g.right-g.reserve;
    for(const x of [3,edge-3]){
      for(const y of [3,g.main-3]){
        const {left,top}=placeCard(g,x,y,248,188,[{left:edge,right:g.right,top:0,bottom:g.main}]);
        assert.ok(left>=0&&top>=0&&left+248<=edge&&top+188<=g.bottom);
        assert.ok(x<left||x>left+248);
      }
    }
  }
});
