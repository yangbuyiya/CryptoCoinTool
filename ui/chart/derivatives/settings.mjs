// Public contract tools have their own schema. No legacy indicator keys or account preferences.
const select=(name,value,options)=>({name,value,options});
const number=(name,value,min,max,step=1)=>({name,value,min,max,step});
const period=select('采样周期','5m',['5m','15m','30m','1H','4H']);
const minimum=number('最少张数',0,0,Number.MAX_VALUE,'any');
export const tools={
  events:{name:'实时爆仓',note:'OKX 公开样本，按发生时刻显示',fields:{
    direction:select('方向','全部',['全部','多仓','空仓','未知']),minimum,limit:select('最近条数',50,[20,50,100])}},
  distribution:{name:'多空爆仓分布',note:'仅统计采集期间的公开爆仓样本',fields:{
    minutes:select('回看（分）',60,[15,60,240,720,1440]),bins:number('价格档数',24,4,100),minimum}},
  oi:{name:'持仓量 OI',note:'当前合约未平仓总量与变化',fields:{
    unit:select('单位','张',['张','币','USD']),period}},
  ratio:{name:'多空人数比',note:'合约净多人数与净空人数之比',fields:{
    period,baseline:{name:'基线 1.0',value:true}}},
  funding:{name:'资金费率',note:'区分预测和已结算费率',fields:{
    count:select('历史期数',30,[10,30,90]),countdown:{name:'倒计时',value:true}}},
  heatmap:{name:'清算热力图',note:'本地估算 · 同列相对强度，依据标记价与历史 OI',fields:{
    hours:select('回看（时）',24,[6,12,24,48]),
    halfLife:number('半衰期（时）',6,1,48),
    mmr:number('假设维持率 %',.5,0,2,.01),
    step:select('价档宽度 %',.25,[.1,.25,.5,1]),
    direction:select('方向','全部',['全部','多仓','空仓']),
    threshold:number('最低强度',10,0,100),
    transparency:number('透明度 %',65,20,95),
    leverage:{name:'杠杆假设',value:[10,25,50],choices:[5,10,20,25,50,100]}}}
};
export const toolIds=Object.keys(tools);
export function defaults(key){
  return structuredClone(Object.fromEntries(Object.entries(tools[key].fields).map(([id,f])=>[id,f.value])));
}
export function validate(key,params){
  for(const [id,f] of Object.entries(tools[key].fields)){
    const v=params?.[id];
    if(f.choices){
      if(!Array.isArray(v)||!v.length||new Set(v).size!==v.length||!v.every(n=>f.choices.includes(n)))return '至少选一档有效杠杆';
    }else if(f.options){
      if(!f.options.includes(v))return f.name+'无效';
    }else if(typeof f.value==='boolean'){
      if(typeof v!=='boolean')return f.name+'无效';
    }else if(!Number.isFinite(v)||v<f.min||v>f.max||(f.step===1&&!Number.isInteger(v))){
      return f.name+(f.step==='any'?'须为非负数':'须在 '+f.min+' 到 '+f.max+' 之间');
    }
  }
  if(key==='heatmap'&&params.leverage.some(n=>params.mmr*n>=100))return '假设维持率必须小于每档杠杆的倒数';
}
export function summary(key,params){
  return Object.entries(tools[key].fields).map(([id,{name}])=>{
    const v=params[id];
    return name+' '+(Array.isArray(v)?v.join(' / ')+'×':typeof v==='boolean'?v?'开':'关':v);
  }).join('　');
}
