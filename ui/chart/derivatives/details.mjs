import {element,button} from '../controls.mjs';
import {sides,distribution} from './events.mjs';
import {eventText} from './overlay.mjs';
import {legend,peakLines} from './heat.mjs';
import {utc,delta,oiKey,periodMs,signed,num,rate,nextFunding,countdown,sampleText} from './stats.mjs';
import {tools,summary} from './settings.mjs';

export const labels={events:'爆仓',distribution:'分布',oi:'OI',ratio:'人数比',funding:'费率',heatmap:'热图'};
const range=b=>num(b.low)+(b.low===b.high?'':'–'+num(b.high));
const size=s=>num(s.size)+' 张 / '+s.count+' 条';
const states={live:'已连接',offline:'中断',connecting:'连接中'};
const small=t=>element('small',t);
const heading=t=>element('h4',t);
const historyRows=(feed,key,p)=>feed.read(key==='ratio'?key:key+'History',p.period);
function current(key,p,feed,history){
  const live=!history&&key!=='ratio';
  const row=(live?feed.read(key):historyRows(feed,key,p)).at(-1);
  return {text:sampleText(key,row,p,feed.end(),live),row};
}
export function brief(key,p,feed,history){
  if(key==='events'||key==='distribution'){
    const book=feed.stream.book,at=feed.end();
    const count=key==='events'?book.recent(at,p).length:book.sample(at,p).length;
    return (feed.stream.state==='offline'?'中断 · ':'')+(count?count+' 条':'未收到');
  }
  if(key==='heatmap'){
    const h=feed.heat;
    if(!h)return legend+' · 加载中';
    const time=utc(h.cutoff);
    return legend+' · 标记价 v'+h.version+' '+(h.cutoff?time.slice(6,11)+' UTC':'—')+
      (h.cutoff&&feed.end()-h.cutoff>=300000?' 过期':h.reason?' 暂缺':'');
  }
  return current(key,p,feed,history).text;
}
function samples(body,key,p,feed,history){
  const {book,state}=feed.stream,end=feed.end(),start=end-(p.minutes??1440)*60000;
  const coverage=book.coverage(start,end);
  const list=key==='events'?book.recent(end,p):book.sample(end,p);
  body.append(heading('OKX 公开爆仓样本 · '+(history?'历史':states[state]||'等待')),
    small('统计窗口 '+utc(start)+' 至 '+utc(end)),
    small('采集覆盖 '+(coverage.spans.length?coverage.spans.map(([a,b])=>utc(a)+' 至 '+utc(b)).join('，'):'未覆盖')+
      (coverage.gaps?' · 有缺口':'')+(coverage.truncated?' · 已截断':'')),
    small('仅统计收到的推送。无唯一编号时仅对 10 秒内的相同帧去重，可能遗漏或重复。'));
  if(!list.length){body.append(heading('未收到符合条件的样本'));return;}
  if(key==='events'){
    for(const r of list){
      const line=element('article',eventText(r));line.dataset.side=r.side;body.append(line);
    }
    return;
  }
  const {bins,peaks}=distribution(list,p.bins);
  for(const side of ['long','short']){
    const top=peaks[side];
    body.append(heading(sides[side]+(top.length>1?'并列':'')+'峰值 · '+(top.length?num(top[0][side].size)+' 张':'未观察到')));
    if(top.length)body.append(small(top.map(range).join('、')+' USDT'));
  }
  const max=Math.max(...bins.map(b=>Math.max(b.long.size,b.short.size)));
  body.append(small('报告价 USDT · 左闭右开，末档含上沿'));
  for(const b of bins.toReversed()){
    const line=element('article',range(b)),meter=element('div',null,'sample-meter');
    for(const side of ['long','short']){
      const part=element('span',sides[side]+' '+size(b[side]));
      part.dataset.side=side;part.style.setProperty('--portion',(max?b[side].size/max*100:0)+'%');
      meter.append(part);
    }
    line.append(meter,small('未知 '+size(b.unknown)));body.append(line);
  }
}
function spark(rows,field,step,baseline){
  const node=(tag,attrs)=>{
    const el=document.createElementNS('http://www.w3.org/2000/svg',tag);
    for(const [k,v] of Object.entries(attrs))el.setAttribute(k,v);
    return el;
  };
  const svg=node('svg',{viewBox:'0 0 340 86',class:'contract-curve','aria-hidden':'true'});
  const values=rows.map(r=>r[field]).filter(Number.isFinite);
  if(baseline)values.push(1);
  if(!values.length)return svg;
  const lo=Math.min(...values),hi=Math.max(...values),t0=rows[0].ts,span=rows.at(-1).ts-t0||1;
  const y=v=>lo===hi?43:78-(v-lo)/(hi-lo)*70;
  if(baseline)svg.append(node('path',{d:'M0 '+y(1)+'h340',stroke:'var(--muted)','stroke-dasharray':'3 3'}));
  let d='',prev;
  for(const row of rows){
    const v=row[field];
    if(!Number.isFinite(v)){prev=null;continue;}
    const x=4+(row.ts-t0)/span*332;
    d+=(prev&&(!step||row.ts-prev.ts===step)?'L':'M')+x+' '+y(v);
    svg.append(node('circle',{cx:x,cy:y(v),r:1.6,fill:'var(--link)'}));prev=row;
  }
  svg.append(node('path',{d,fill:'none',stroke:'var(--link)','stroke-width':1.5}));
  return svg;
}
function stats(body,key,p,feed,history){
  const rows=historyRows(feed,key,p).slice(-(p.count||100));
  const {text,row}=current(key,p,feed,history);
  const name=key==='ratio'?'净多人数 / 净空人数':tools[key].name;
  body.append(heading(name+' · '+text),small('OKX · '+utc(row?.ts)));
  if(key==='oi')body.append(small('相邻历史样本变化 '+signed(delta(rows,p.unit,p.period))+' '+p.unit));
  if(key==='funding'&&!history){
    body.append(small('资金费时间 '+utc(row?.fundingTime)+' · 下期 '+utc(row?.nextFundingTime)),
      small('状态 '+(row?.settState==='processing'?'结算中':nextFunding(row,feed.end())?'等待结算':'等待更新')+
        (p.countdown?' · '+countdown(row,feed.end()):'')));
  }
  if(!rows.length){body.append(small('暂无历史数据'));return;}
  const field=key==='oi'?oiKey(p.unit):key==='ratio'?'ratio':'realizedRate';
  const format=v=>key==='funding'?rate(v):num(v)+(p.unit?' '+p.unit:'');
  const values=rows.map(r=>r[field]).filter(Number.isFinite);
  body.append(heading((p.period||'实际结算')+' · '+rows.length+' 期'+(p.baseline?' · 虚线为 1.0':'')),
    spark(rows,field,periodMs[p.period],p.baseline),
    small('低 '+format(Math.min(...values))+'　高 '+format(Math.max(...values))+'　从左至右按时间排列'));
  for(const r of rows.reverse())body.append(element('article',utc(r.ts)+'　'+format(r[field])));
}
function heatmap(body,p,feed,geom){
  const h=feed.heat;
  body.append(heading(legend+' · 标记价模型 v'+(h?.version??1)),
    small('只比较同一列的价档。红色为多仓，蓝色为空仓。强度无法换算成真实清算金额或概率。'),
    small('调整参数请前往「指标 → 合约 → 清算热力图」。移动至热区按 H 查当时的峰值。'));
  if(!h){body.append(small('等待 5 分钟 OI 与已确认标记价'));return;}
  const col=h.columns.at(-1);
  body.append(heading('有效截止 '+utc(h.cutoff)),small('缺口 '+h.gaps+' 期 · 预热缺口 '+h.warmupGaps+' 期'));
  if(h.reason)body.append(small(h.reason));
  if(!col)return;
  body.append(small('参考标记价 '+num(col.mark)+' USDT · '+utc(col.time)));
  for(const line of peakLines(col,geom))body.append(element('article',line));
}
export function details(body,key,p,feed,frame){
  const {view,history,geom}=frame;
  body.replaceChildren(heading('OKX · '+view.symbol.split(':').at(-1)+' · '+tools[key].name),small(summary(key,p)));
  const error=feed.error(key,p);
  if(error){
    const warning=element('div',error+' · 数据可能过期 ','chart-error');
    warning.append(button('重试',feed.retry));body.append(warning);
  }
  if(history)body.append(small('回看截止 '+utc(feed.end())+' · 实时采集暂停'));
  if(key==='events'||key==='distribution')samples(body,key,p,feed,history);
  else if(key==='heatmap')heatmap(body,p,feed,geom);
  else stats(body,key,p,feed,history);
}
