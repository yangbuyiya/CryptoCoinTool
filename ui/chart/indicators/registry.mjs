const ranges={
  period:['周期',1,500],left:['左侧',1,100],right:['右侧',1,100],tolerance:['容差 %',.001,100,.001],
  touches:['最少触点',2,100],window:['回看',1,500],multiplier:['倍数',.01,100,.01],
  fast:['快线',1,500],slow:['慢线',1,500],signal:['信号',1,500],k:['K 平滑',1,100],d:['D 平滑',1,100],
  bins:['档数',2,200],lower:['下限',0,99],upper:['上限',1,100],
};
export const rangeOf=field=>ranges[field];
const turns={left:5,right:5};
const level=['support','resistance'];
const paints=['#538fff','#e9a63f','#b47aef','#28bba2','#db799e','#56accc'];
const lines=id=>[7,25,99].map((period,i)=>({
  id,key:id+(i+1),name:id.toUpperCase()+' '+(i+1),params:{period},color:paints[i+(id==='ema'?3:0)],
  note:id==='ema'?'收盘指数均线，完整窗口均值起算':'收盘简单移动平均线',
}));
export const definitions=[
  {id:'swing',name:'自动水平线',group:'撑压线',params:turns,outputs:level,note:'严格高低点，右侧收盘后生效，突破后失效'},
  {id:'channel',name:'动态撑压线',group:'撑压线',params:{window:20},outputs:level,note:'最近 N 根已收盘 K 线的最高与最低价'},
  {id:'zone',name:'撑压区域',group:'撑压线',params:{...turns,tolerance:.2,touches:2},outputs:[...level,'supportInner','resistanceInner'],note:'同侧高低点按价差聚合，突破按区域外沿判断'},
  {id:'trend',name:'趋势撑压线',group:'撑压线',params:turns,outputs:level,note:'连接同侧两个拐点，从第二点确认后向右投影'},
  {id:'pivot',name:'昨日枢轴位',group:'撑压线',outputs:[...level,'pivot'],daily:true,note:'上一完整 UTC 日的 P、R1 和 S1'},
  {id:'supertrend',name:'超级趋势',params:{period:10,multiplier:3},outputs:['upper','lower','direction'],note:'Wilder ATR，收盘严格穿越才翻转'},
  ...lines('ma'),...lines('ema'),
  {id:'boll',name:'布林带 BOLL',params:{period:20,multiplier:2},outputs:['upper','middle','lower'],note:'收盘均线 ± 倍数 × 总体标准差'},
  {id:'macd',name:'MACD',group:'副图',legacy:true,params:{fast:12,slow:26,signal:9},outputs:['dif','dea','hist'],note:'只调整图表显示，趋势方案沿用原参数'},
  {id:'rsi',name:'RSI',group:'副图',pane:true,params:{period:14,lower:30,upper:70},note:'Wilder 平滑，横盘分母为零时留空'},
  {id:'kdj',name:'KDJ',group:'副图',pane:true,params:{period:9,k:3,d:3},outputs:['k','d','j'],note:'K、D 从 50 起算，平区留空'},
  {id:'atr',name:'ATR',group:'副图',pane:true,params:{period:14},note:'真实波幅的 Wilder 均值'},
  {id:'volume',name:'成交量',group:'量能',volume:true,legacy:true,note:'现货为基础币，永续成交量为合约张数'},
  {id:'vwap',name:'日内 VWAP',group:'量能',volume:true,prefix:true,note:'典型价按量加权，每日 UTC 0 点重置'},
  {id:'vpvr',name:'量价分布 VPVR',group:'量能',volume:true,viewport:true,params:{bins:24},note:'悬停横条看估算成交量和占比，点工具栏读数查看全部价档'},
];
export function register(items){
  const registry=new Map();
  for(const item of items){
    const key=item.key||item.id;
    if(!key||registry.has(key))throw Error('重复或空指标 '+key);
    const spec={version:1,key,group:'主图',color:'#18b6a3',params:{},outputs:['value'],...item};
    spec.inputs=['high','low','close',...(spec.volume?['volume']:[])];
    spec.warmup=p=>p.left?p.left+p.right+1:p.window||(p.period||1)+Number(item.id==='rsi');
    registry.set(key,Object.freeze(spec));
  }
  return registry;
}
export const registry=register(definitions);
export function validate(spec,params){
  if(!params||typeof params!=='object'||Array.isArray(params))return '参数格式无效';
  for(const k of Object.keys(spec.params)){
    const [label,min,max,step]=ranges[k],v=params?.[k];
    if(!Number.isFinite(v)||v<min||v>max||(!step&&!Number.isInteger(v)))return label+'需为 '+min+' 到 '+max+(step?' 之间的数字':' 之间的整数');
  }
  if(params.fast>=params.slow)return '快线周期须小于慢线周期';
  if(params.lower>=params.upper)return '下限须小于上限';
}
export function restore(raw={},catalog=registry){
  const items=new Map();
  for(const spec of catalog.values()){
    const saved=raw[spec.key],valid=saved?.version===spec.version&&!validate(spec,saved.params);
    const params={...spec.params};
    if(valid)for(const k of Object.keys(params))params[k]=saved.params[k];
    items.set(spec.key,{spec,params,on:valid&&saved.on===true&&!spec.legacy,
      warning:saved&&!valid?'参数或版本不兼容，已隔离':''});
  }
  return items;
}
export function unavailable(s,v){
  if(s.volume&&v.hasVolume===false)return '标记价没有成交量';
  if(s.prefix&&['1d','1w','1M'].includes(v.interval))return '日内指标仅支持分钟和小时周期';
  if(s.daily&&['1w','1M'].includes(v.interval))return '周线和月线不显示昨日枢轴';
}
export function formula({spec,params}){
  if(spec.id==='rsi')return {period:params.period};
  return params;
}
export const isDefault=item=>Object.entries(item.spec.params).every(([k,v])=>item.params[k]===v);
export const enabled=(item,layers)=>item.spec.legacy?layers[item.spec.key]:item.on;
