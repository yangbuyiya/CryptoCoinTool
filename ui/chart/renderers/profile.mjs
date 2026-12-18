import {element} from '../controls.mjs';

const amount=new Intl.NumberFormat('en-US',{maximumSignificantDigits:8});
const compact=new Intl.NumberFormat('en-US',{notation:'compact',maximumSignificantDigits:4});
const totals=new WeakMap();
export function volumeUnit(view){
  if(view.source==='okxLast')return '张';
  if(view.source==='okxMark'||view.hasVolume===false)return '';
  return (view.ownerSymbol||view.symbol||'').replace(/-?USDT$/,'')||'基础币';
}
function totalOf(profile){
  // Each calculation returns a fresh, immutable array. Pointer moves reuse it.
  if(!totals.has(profile))totals.set(profile,profile.reduce((sum,b)=>sum+b.volume,0));
  return totals.get(profile);
}
function priceRange({low,high}){
  if(low===high)return String(low);
  const digits=Math.max(0,Math.min(18,1-Math.floor(Math.log10(high-low))));
  const a=low.toFixed(digits),b=high.toFixed(digits);
  return a===b?low+'–'+high:a+'–'+b;
}
export function binReading(profile,i,unit){
  const bin=profile[i],total=totalOf(profile);
  const percent=total>0?100*(bin.volume/total):null;
  const share=percent===null?'—':percent>0&&percent<.01?'<0.01%':percent.toFixed(2)+'%';
  return {range:priceRange(bin),volume:amount.format(bin.volume)+' '+unit,share};
}
export function profileSummary({profile,poc,reason},unit){
  if(poc==null||!profile[poc]?.volume)return 'VPVR · '+(reason||'暂无成交量');
  const {range,volume,share}=binReading(profile,poc,unit);
  return 'VPVR '+profile.length+' 档 · 最大档 ≈ '+volume+' · '+share+' @ '+range;
}
export function appendProfile(body,{profile,poc},unit){
  if(!profile.length||!unit)return;
  const block=element('section',null,'vpvr-details'),table=element('table');
  block.append(element('strong','量价分布 · 可见区间快照'),
    element('small','仅统计图中已收盘 K 线，按价位估算分配。占比以区间总成交量为基准。'));
  const head=element('tr');
  for(const name of ['价格区间','估算量（'+unit+'）','占比'])head.append(element('th',name));
  const data=element('tbody');
  for(let i=profile.length-1;i>=0;i--){
    const {range,share}=binReading(profile,i,unit);
    const row=element('tr');
    const price=element('td',range);
    if(i===poc){
      row.className='vpvr-peak';price.prepend(element('b','最大'));
    }
    row.append(price,element('td',amount.format(profile[i].volume)),element('td',share));
    data.append(row);
  }
  table.append(head,data);block.append(table);body.append(block);
}

// The rightmost 24% is the profile's reading area. Keep the SVG passive so
// candles, drawings and chart panning still share a single pointer handler.
export function drawProfile(group,svg,{profile,poc},geom,unit){
  if(poc==null||!profile[poc]?.volume||!unit)return;
  const {right,reserve,y,main}=geom,edge=right-reserve,width=edge*.24;
  const max=profile[poc].volume;
  const bands=profile.map((bin,i)=>{
    const top=y(bin.high),bottom=y(bin.low),mid=(top+bottom)/2;
    const w=width*(bin.volume/max),peak=i===poc;
    const bar=svg(group,'rect',{x:edge-w,y:top,width:w,height:Math.max(1,bottom-top-.5),
      fill:peak?'var(--slow)':'var(--fast)',opacity:peak?.55:.21,'data-vpvr-bin':i});
    return {bar,top,bottom,mid,w,peak};
  });
  for(const [i,{mid,top,bottom,peak,w}] of bands.entries()){
    const value=compact.format(profile[i].volume);
    if(!peak&&(bottom-top<14||w<value.length*6.5+9))continue;
    const text=svg(group,'text',{x:edge-4,y:mid+3.5,'text-anchor':'end',fill:'var(--text)',
      stroke:'var(--surface)','stroke-width':3,'paint-order':'stroke','data-vpvr-label':i});
    text.textContent=peak?'最大 ≈ '+value+' '+unit:value;
  }
  let selected=-1,tip,shared,fragment;
  return (x,py,unified=false)=>{
    const next=x>=edge-width&&x<=edge&&py>=0&&py<=main?bands.findIndex(({top,bottom},i)=>
      top===bottom?Math.abs(py-top)<=4:py<=bottom&&(py>top||i===bands.length-1&&py===top)):-1;
    if(next===selected&&shared===unified)return fragment;
    if(selected>=0)bands[selected].bar.setAttribute('opacity',bands[selected].peak?.55:.21);
    tip?.remove();selected=next;shared=unified;fragment=null;
    if(next<0)return;
    const {bar,mid,peak}=bands[next];
    bar.setAttribute('opacity',.85);
    const {range,volume,share}=binReading(profile,next,unit);
    const line1=(peak?'最大档':'价格档')+'  '+range+' USDT';
    const line2='估算量  '+volume+'  ·  '+share;
    if(unified){
      fragment={index:next,range:line1,volume:line2};
      return fragment;
    }
    const boxWidth=Math.min(edge-14,Math.max(176,Math.max(line1.length,line2.length)*6.5+38));
    const left=Math.max(10,edge-width-boxWidth-8),top=Math.max(3,Math.min(main-45,mid-21));
    tip=svg(group,'g',{'data-vpvr-tip':next,transform:'translate('+left+' '+top+')'});
    svg(tip,'rect',{x:0,y:0,width:boxWidth,height:42,fill:'var(--raised)',stroke:'var(--edge)',rx:5});
    svg(tip,'text',{x:9,y:16,fill:'var(--muted)'}).textContent=line1;
    svg(tip,'text',{x:9,y:32,fill:'var(--text)'}).textContent=line2;
  };
}
