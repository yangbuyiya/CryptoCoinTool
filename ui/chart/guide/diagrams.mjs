// Small, self-contained reading examples. All coordinates are illustrative screen
// positions, independent of the user's chart, preferences and live data.
const up='var(--up)',down='var(--down)',fast='var(--fast)',slow='var(--slow)';
const muted='var(--muted)',link='var(--link)';
const x=i=>12+14*i;
function node(parent,tag,attrs){
  const el=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [key,value] of Object.entries(attrs))el.setAttribute(key,String(value));
  parent?.append(el);
  return el;
}
function line(s,d,stroke,dash='none',opacity=1,width=1.6){
  node(s,'path',{d,stroke,fill:'none',opacity,'stroke-width':width,
    'stroke-linejoin':'round','stroke-linecap':'round','stroke-dasharray':dash});
}
function dot(s,cx,cy,fill,r=2.6){node(s,'circle',{cx,cy,r,fill});}
function text(s,left,y,name,anchor='start'){
  node(s,'text',{x:left,y:y+3.5,'text-anchor':anchor,fill:'var(--text)','font-size':10.5}).textContent=name;
}
function key(s,y,color,name){
  dot(s,276,y,color,3);
  text(s,284,y,name);
}
function trace(s,ys,color,dash,step=false){
  const d=ys.map((y,i)=>y==null?'':ys[i-1]==null?'M'+x(i)+' '+y:
    step?'H'+x(i)+'V'+y:'L'+x(i)+' '+y).join('');
  line(s,d,color,dash);
}

const prices=[54,47,42,44,34,28,33,41,48,54,48,42,33,26,31,34,25,20,23];
function bars(s,ys=prices,opacity=.62){
  const g=node(s,'g',{opacity});
  return ys.map((close,i)=>{
    const open=close+Math.max(-7,Math.min(7,(ys[i-1]??close+5)-close));
    const top=Math.min(open,close),bottom=Math.max(open,close);
    const color=close<open?up:down;
    line(g,'M'+x(i)+' '+(top-4)+'V'+(bottom+4),color,'none',1,1);
    node(g,'rect',{x:x(i)-3,y:top,width:6,height:Math.max(1,bottom-top),fill:color});
    return {high:top-4,low:bottom+4};
  });
}
function candles(s){
  for(const [cx,color,rising] of [[79,up,true],[237,down,false]]){
    line(s,'M'+cx+' 10V72',color);
    node(s,'rect',{x:cx-13,y:24,width:26,height:34,fill:color,rx:1});
    for(const y of [10,72]){
      line(s,'M'+(cx-4)+' '+y+'h-24',muted,'2 3',.8,1);
      text(s,cx-32,y,y===10?'最高':'最低','end');
    }
    for(const y of [24,58]){
      line(s,'M'+(cx+17)+' '+y+'h19',muted,'2 3',.8,1);
      text(s,cx+40,y,(y===24)===rising?'收盘':'开盘');
    }
  }
}
function swing(s){
  const data=bars(s,[52,41,26,16,25,32,43,53,66,57,48,42,35,30,32,28,24,27,23]);
  for(const [i,y,color,name] of [[3,data[3].high,up,'阻力'],[8,data[8].low,down,'支撑']]){
    const confirmed=x(i+2);
    line(s,'M'+x(i)+' '+y+'H'+confirmed,muted,'2 3');
    dot(s,x(i),y,muted);
    dot(s,confirmed,y,color);
    line(s,'M'+confirmed+' '+y+'H264',color);
    key(s,y,color,name);
  }
  text(s,10,12,'拐点');
  text(s,188,59,'右侧 2 根确认');
}
function channel(s){
  node(s,'rect',{x:x(15)-6,y:5,width:54,height:72,rx:3,fill:fast,opacity:.09});
  const data=bars(s);
  for(const [field,fn,color,label] of [['high',Math.min,up,'最高'],['low',Math.max,down,'最低']]){
    const rail=data.map((_,i)=>i<3?null:fn(...data.slice(i-3,i+1).map(b=>b[field])));
    trace(s,rail,color,'5 3',true);
    key(s,rail.at(-1),color,label);
  }
  text(s,265,66,'最近 4 根','end');
}
// Use the same two pairs of confirmed turning points to illustrate the
// difference between clusters of nearby prices and sloping projections.
function turns(s,zone){
  const data=bars(s,[50,30,15,29,46,65,53,40,30,23,39,48,58,50,42,39,40,43,45]);
  for(const [i,field,color,label] of [[2,'high',up,'阻力'],[5,'low',down,'支撑']]){
    const a=data[i][field],b=data[i+7][field],start=i+9;
    dot(s,x(i),a,color);
    dot(s,x(i+7),b,color);
    if(zone){
      node(s,'rect',{x:x(start),y:Math.min(a,b),width:x(18)-x(start),height:Math.abs(b-a),fill:color,opacity:.22});
      for(const y of [a,b])line(s,'M'+x(start)+' '+y+'H264',color,'2 2');
      key(s,(a+b)/2,color,label+'区');
    }else{
      const project=j=>a+(j-i)*(b-a)/7;
      line(s,'M'+x(i)+' '+a+'L'+x(start)+' '+project(start),muted,'2 3',.75,1);
      line(s,'M'+x(start)+' '+project(start)+'L264 '+project(18),color,'9 3 2 3');
      key(s,project(18),color,label);
    }
  }
}
function pivot(s){
  bars(s);
  for(const [y,color,label] of [[11,up,'R1'],[41,fast,'P'],[71,down,'S1']]){
    line(s,'M10 '+y+'H264',color,'6 5');
    key(s,y,color,label);
  }
}
function supertrend(s){
  bars(s,[19,26,24,32,39,36,48,57,52,44,31,28,32,25,19,26,21,15,18]);
  line(s,'M12 9H54L68 18H82L96 26L110 36H138',up,'none',1,2.1);
  line(s,'M152 61L166 53H194L208 45H236L250 37H264',down,'none',1,2.1);
  key(s,16,up,'下行');
  key(s,37,down,'上行');
  text(s,151,73,'翻转');
}
function average(s,id){
  bars(s);
  const color={ma:'#538fff',ema:'#28bba2',vwap:'#18b6a3'}[id];
  let ys;
  if(id==='ma')ys=prices.map((p,i)=>i<2?null:(p+prices[i-1]+prices[i-2])/3);
  else if(id==='ema'){
    ys=[null,null,(prices[0]+prices[1]+prices[2])/3];
    for(const price of prices.slice(3))ys.push((ys.at(-1)+price)/2);
  }else ys=[53,51,48,47,45,42,40,40,41,43,43,43,42,40,40,39,38,36,35];
  trace(s,ys,color);
  key(s,ys.at(-1),color,id.toUpperCase());
}
function boll(s){
  bars(s);
  const mid=[48,46,45,43,41,39,38,38,39,41,43,43,41,38,34,32,30,28,26];
  const span=[18,18,17,15,15,16,16,15,16,21,20,18,18,20,17,15,15,15,14];
  for(const [n,color,label] of [[-1,up,'上轨'],[0,slow,'中轨'],[1,down,'下轨']]){
    const ys=mid.map((p,i)=>p+n*span[i]);
    trace(s,ys,color);
    key(s,ys.at(-1),color,label);
  }
}
function histogram(s,values,zero,absolute=false){
  values.forEach((v,i)=>node(s,'rect',{x:x(i)-4,y:zero-(absolute?Math.abs(v):Math.max(0,v)),width:8,height:Math.abs(v),
    fill:v>0?up:down,opacity:.68,rx:1}));
  line(s,'M6 '+zero+'H270',muted,'none',.45,1);
}
function macd(s){
  const dif=[59,65,61,54,43,29,19,14,17,22,36,46,56,61,58,50,39,30,24];
  const dea=[45,49,51,52,50,46,40,35,31,29,30,33,38,43,46,47,45,42,38];
  const scale=v=>41+(v-41)*.8;
  histogram(s,dea.map((v,i)=>2*(scale(v)-scale(dif[i]))),41);
  trace(s,dif.map(scale),fast);
  trace(s,dea.map(scale),slow);
  key(s,25,fast,'DIF');
  key(s,40,slow,'DEA');
  text(s,284,60,'差值柱');
}
function rsi(s){
  for(const [y,name] of [[25,'70'],[57,'30']]){
    line(s,'M8 '+y+'H264',muted,'3 4',.7,1);
    text(s,284,y,name);
  }
  trace(s,[42,29,22,11,15,26,32,44,37,46,55,67,63,51,56,48,34,30,39],fast);
  key(s,40,fast,'RSI');
}
function kdj(s){
  const k=[46,42,38,31,28,29,33,39,48,51,55,53,48,42,36,33,31,34,39];
  const d=[49,47,44,40,36,34,34,36,40,44,48,50,49,47,43,40,37,36,37];
  trace(s,k.map((v,i)=>3*v-2*d[i]),'#ae77ff');
  trace(s,k,fast);
  trace(s,d,slow);
  key(s,24,fast,'K');
  key(s,41,slow,'D');
  key(s,58,'#ae77ff','J');
}
function atr(s){
  trace(s,[63,60,62,59,61,55,48,35,30,17,24,14,20,26,33,36,41,44,49],fast);
  key(s,49,fast,'ATR');
  text(s,17,44,'波幅小');
  text(s,181,15,'波幅大');
}
function volume(s){
  histogram(s,[23,29,17,-21,38,57,-28,-36,-20,-19,28,51,62,45,-32,-17,23,37,-21],73,true);
  key(s,25,up,'上涨');
  key(s,48,down,'下跌');
}
function vpvr(s){
  bars(s,prices.slice(0,13));
  [12,26,45,31,54,85,60,39,28,12].forEach((w,i)=>{
    node(s,'rect',{x:270-w,y:6+i*7,width:w,height:6,rx:1,fill:w===85?slow:fast,opacity:.8});
  });
  text(s,280,44,'最大量');
}
function fib(s){
  line(s,'M18 71L247 11',link,'4 4');
  for(const [percent,color,labelY] of [[0,link,11],[38.2,link,28],[50,slow,41],[61.8,link,54],[100,link,71]]){
    const y=11+percent*.6;
    line(s,'M18 '+y+'H264',color,'none',.8,1.2);
    line(s,'M264 '+y+'L278 '+labelY,color,'none',.8,1);
    text(s,283,labelY,percent+'%');
  }
  for(const [cx,cy] of [[18,71],[247,11]])node(s,'circle',{cx,cy,r:3,fill:'var(--raised)',stroke:link});
}
const examples={
  candles,swing,channel,zone:s=>turns(s,true),trend:s=>turns(s,false),pivot,supertrend,
  ma:s=>average(s,'ma'),ema:s=>average(s,'ema'),boll,macd,rsi,kdj,atr,volume,vwap:s=>average(s,'vwap'),vpvr,fib,
};
export function diagram(id){
  if(!Object.hasOwn(examples,id))return null;
  const svg=node(null,'svg',{viewBox:'0 0 336 82',width:'100%',role:'img','aria-label':'读图示例'});
  examples[id](svg);
  return svg;
}
