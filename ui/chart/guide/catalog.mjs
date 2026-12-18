import {registry,rangeOf} from '../indicators/registry.mjs';
import {lessons} from './lessons.mjs';
import {tools} from './tools.mjs';
import {contractLessons} from '../derivatives/lessons.mjs';

export const groups=['撑压线','主图','副图','量能','工具','合约'];
const aliases={
  swing:'水平支撑 压力位 前高 前低 swing',channel:'通道 唐奇安 channel',
  zone:'支撑区 压力带 zone',trend:'斜线 趋势线 trendline',pivot:'pivot',
  boll:'bollinger',volume:'vol',fib:'fib fibonacci',market:'binance okx',candles:'蜡烛图 OHLC',
  rsi:'超买 超卖',account:'持仓 挂单 强平价',vwap:'均价线'
};
export const topics=new Map();
for(const spec of registry.values()){
  const {id,group,key}=spec;
  if(!lessons[id])continue;
  if(!topics.has(id))topics.set(id,{id,group,keys:[],...lessons[id]});
  topics.get(id).keys.push(key);
}
for(const [id,tool] of Object.entries(tools))topics.set(id,{id,group:'工具',keys:[],...tool});
for(const [id,lesson] of Object.entries(contractLessons))topics.set(id,{id,group:'合约',keys:[],...lesson});

const normalize=text=>text.toLowerCase().replace(/\s+/g,'');
export function findTopics(group,query=''){
  const term=normalize(query);
  const all=[...topics.values()];
  if(!term)return all.filter(t=>t.group===group);
  const matches=t=>normalize(t).includes(term);
  const score=t=>{
    if(aliases[t.id]?.split(' ').some(alias=>normalize(alias)===term))return 4;
    if(matches(t.title)||t.keys.some(k=>matches(registry.get(k).name)))return 3;
    if(matches([t.group,t.purpose,aliases[t.id],t.group==='撑压线'?'支撑 阻力 压力':''].join('|')))return 2;
    return Number(matches(t.meaning+'|'+t.tuning));
  };
  return all.map(t=>[t,score(t)]).filter(([,n])=>n).sort((a,b)=>b[1]-a[1]).map(([t])=>t);
}

function parameter(name,value){
  if(name==='tolerance')return '容差 '+value+'%';
  return rangeOf(name)[0]+' '+value;
}
export function parameters(topic,items,selected){
  const keys=selected?[selected]:topic.keys;
  return keys.map(key=>{
    const spec=registry.get(key);
    const params=items.get(key)?.params||spec.params;
    const values=Object.keys(spec.params).map(k=>parameter(k,params[k]));
    if(topic.keys.length>1)return spec.name+' · '+values.join('  ');
    return values.join('　');
  }).join('　');
}
