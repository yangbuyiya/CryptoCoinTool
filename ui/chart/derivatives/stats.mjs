export const periodMs={'5m':300000,'15m':900000,'30m':1800000,'1H':3600000,'4H':14400000};
export const oiKey=unit=>({'张':'oi','币':'oiCcy',USD:'oiUsd'})[unit];
export const utc=time=>Number.isFinite(time)?new Date(time).toISOString().slice(5,19).replace('T',' ')+' UTC':'—';
export function num(n){
  if(!Number.isFinite(n))return '—';
  if(n&&Math.abs(n)<.0001)return Number(n.toPrecision(6)).toString();
  return n.toLocaleString('en-US',{maximumSignificantDigits:8});
}
export const signed=n=>(n>0?'+':'')+num(n);
export const rate=n=>Number.isFinite(n)?signed(Number((n*100).toPrecision(8)))+'%':'—';
export function asOf(rows,time,key='ts'){
  let left=0,right=rows.length;
  while(left<right){
    const i=(left+right)>>1;
    if(rows[i][key]<=time)left=i+1;else right=i;
  }
  return rows[left-1];
}
export function delta(rows,unit,period){
  const [a,b]=rows.slice(-2),field=oiKey(unit);
  if(b?.ts-a?.ts===periodMs[period]&&Number.isFinite(b[field])&&Number.isFinite(a[field]))return b[field]-a[field];
}
export function nextFunding(row,now){
  return [row?.fundingTime,row?.nextFundingTime].find(n=>Number.isFinite(n)&&n>now);
}
export function countdown(row,now){
  if(row?.settState==='processing')return '结算中';
  const time=nextFunding(row,now);
  if(!time)return '等待结算时间';
  const s=Math.ceil((time-now)/1000);
  return [Math.floor(s/3600),Math.floor(s/60)%60,s%60].map(n=>String(n).padStart(2,'0')).join(':');
}
export function sampleText(key,row,p,at,current=false){
  if(!row)return '未覆盖';
  const value=key==='oi'?num(row[oiKey(p.unit)])+' '+p.unit:key==='ratio'?num(Number.isFinite(row.ratio)?+row.ratio.toPrecision(5):null):
    current?'预测 '+rate(row.fundingRate):'最近已结算 '+rate(row.realizedRate);
  const ttl=current?(key==='oi'?30000:120000):periodMs[p.period];
  return value+(at-row.ts>=ttl?' · 过期':'');
}
export function statLines(items,read,at){
  const lines=[];
  for(const [key,name] of [['oi','OI'],['ratio','多空人数比'],['funding','资金费率']]){
    if(!items[key].on)continue;
    const p=items[key].params;
    const rows=read(key==='ratio'?'ratio':key+'History',p.period);
    const row=asOf(rows,at);
    const valid=row&&!(at-row.ts>=periodMs[p.period]);
    lines.push('OKX '+name+' '+(valid?sampleText(key,row,p,at)+' · '+utc(row.ts):row?'— · 过期 '+utc(row.ts):'— · 未覆盖'));
  }
  return lines;
}
