import {numberText} from './model.mjs';

const order=['swing','channel','zone','trend','pivot'];
const roles={support:'支撑',resistance:'压力',pivot:'中枢 P'};
const valid=Number.isFinite;

// Build from the same visible slices and rounded X coordinates as drawMain.
// A gap breaks both step and linear paths. Only filled bands span a full bar.
export function indexLevels(active,geom,span){
  const {main,right,reserve,step,y}=geom;
  const xs=Array.from({length:span.end-span.start},(_,i)=>geom.x(i));
  const lines=[];
  for(const id of order){
    const row=active.find(({item,output})=>item.spec.id===id&&item.spec.group==='撑压线'&&output);
    if(!row)continue;
    const {series}=row.output;
    for(const [side,role] of Object.entries(roles)){
      if(!series[side])continue;
      const values=series[side].slice(span.start,span.end);
      const inner=series[side+'Inner']?.slice(span.start,span.end);
      const label=row.item.spec.name+' · '+role+(id==='pivot'&&side!=='pivot'?(side==='support'?' S1':' R1'):'');
      lines.push({id,side,label,values,inner});
    }
  }
  return (x,py)=>{
    if(!lines.length||!valid(x)||!valid(py)||x<8||x>right-reserve||py<1||py>main-1)return [];
    let lo=0,hi=xs.length;
    while(lo<hi){
      const mid=(lo+hi)>>1;
      if(xs[mid]<=x)lo=mid+1;
      else hi=mid;
    }
    const i=lo-1,hits=[];
    for(const {id,side,label,values,inner} of lines){
      let low,high;
      if(id==='zone'){
        const j=i<0||x>xs[i]+step/2+.5?i+1:i;
        if(j>=xs.length||x<xs[j]-step/2||x>xs[j]+step/2+.5)continue;
        low=Math.min(values[j],inner?.[j]);high=Math.max(values[j],inner?.[j]);
        if(!valid(values[j])||!valid(inner?.[j]))continue;
      }else{
        const value=values[i],next=values[i+1];
        if(!valid(value))continue;
        // At a vertical step use the newly effective price, never the connector.
        if(x!==xs[i]&&!valid(next))continue;
        low=high=id==='trend'&&x!==xs[i]?value+(next-value)*(x-xs[i])/(xs[i+1]-xs[i]):value;
      }
      const top=y(high),bottom=y(low);
      if(!valid(top)||!valid(bottom)||bottom<1||top>main-1)continue;
      const distance=Math.max(0,top-py,py-bottom);
      if(distance>4)continue;
      const text=numberText(low)+(id==='zone'?' – '+numberText(high):'');
      hits.push({id,side,label,text,distance});
    }
    return hits.sort((a,b)=>a.distance-b.distance);
  };
}
