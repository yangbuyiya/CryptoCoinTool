import {exchangeName} from '../../exchange.mjs';
import {priceText} from '../../trend-view.mjs';
import {volumeUnit} from '../renderers/profile.mjs';

const valid=Number.isFinite;
const unavailable='—';
const volumeFormat=new Intl.NumberFormat('en-US',{maximumSignificantDigits:9});

export function barAt(geom,count,x,y){
  if(!geom||!valid(x)||!valid(y)||y<0||y>=geom.bottom||x<9||x>=geom.right||!(geom.step>0))return null;
  const index=Math.floor((x-9)/geom.step+1e-12);
  return index<count?index:null;
}

// The SVG and pointer offsets already share CSS pixels, even on HiDPI screens.
export function pointerPrice(geom,x,y){
  if(!geom||!valid(x)||!valid(y)||x<0||x>=geom.right||y<0||y>=geom.main)return null;
  const {high,range}=geom,top=geom.y(high),height=geom.y(high-range)-top;
  if(!valid(height)||height<=0||!valid(range)||range<=0)return null;
  const price=high-(y-top)*range/height;
  return valid(price)?price:null;
}

// Quote precision alone can lose several pixels after zooming into a narrow range.
export function formatPointer(geom,price,quote){
  if(!valid(price))return unavailable;
  const pixels=geom.y(geom.high-geom.range)-geom.y(geom.high);
  const decimals=String(quote??'').match(/\.(\d+)$/)?.[1].length??0;
  const digits=Math.max(2,decimals,Math.ceil(Math.log10(pixels/geom.range)));
  const rounded=digits<=16?price.toFixed(digits):null;
  if(rounded&&(Number(rounded)!==0||price===0)&&Math.abs(geom.y(Number(rounded))-geom.y(price))<=1)return rounded;
  return String(price);
}

export function numberText(value){
  return valid(value)?String(Number(value.toPrecision(14))):unavailable;
}
// Match the existing chart header. Avoid a long string of zeroes for tiny quotes.
function quote(value){
  if(!valid(value))return unavailable;
  return value&&Math.abs(value)<1e-8?String(Number(value.toPrecision(10))):priceText(value);
}
function percent(value){
  if(!valid(value))return unavailable;
  if(value!==0&&Math.abs(value)<.01)return String(Number(value.toPrecision(3)))+'%';
  return Number(value.toFixed(2))+'%';
}
export function barSummary(view,bar){
  if(!bar)return null;
  const {time,open,high,low,close,volume}=bar,unit=volumeUnit(view);
  const date=new Date(time*1000);
  const live=bar===view.bar;
  const change=valid(open)&&valid(close)?close-open:NaN;
  const ratio=open&&valid(open)?change/open*100:NaN;
  const amplitude=open&&valid(open)&&valid(low)&&valid(high)?(high-low)/open*100:NaN;
  const market={okxMark:'OKX 永续 · 标记价',okxLast:'OKX 永续 · 最新价'}[view.source]
    ||exchangeName(view)+' 现货 · 最新价';
  return {
    market,interval:view.interval,status:live?(bar.closed?'待确认':'形成中'):'已收盘',
    time:valid(time)&&valid(+date)?date.toISOString().slice(0,16).replace('T',' ')+' UTC':unavailable,
    open:quote(open),high:quote(high),low:quote(low),close:quote(close),
    closeLabel:live?'当前':'收',tone:change>0?'up':change<0?'down':'neutral',
    change:valid(change)?(change>0?'+':'')+Number(change.toPrecision(7)):unavailable,
    ratio:(valid(ratio)&&ratio>0?'+':'')+percent(ratio),amplitude:percent(amplitude),
    volume:!unit?'无成交量':valid(volume)?volumeFormat.format(volume)+' '+unit:unavailable,
  };
}
