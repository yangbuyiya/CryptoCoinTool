import {shiftTime} from './interval.mjs';
import {historyPage} from './chart/market-daily.mjs';

// New pages are older than the cursor. Keep recent analysis outside this buffer.
export function prependHistory(rows,page,interval,limit=2400){
  const before=rows[0].time;
  const bars=new Map(rows.map(b=>[b.time,b]));
  for(const bar of page){
    const old=bars.get(bar.time);
    if(old && ['open','high','low','close','volume'].some(key=>old[key]!==bar[key]))throw Error('历史数据冲突');
    if(bar.time<before)bars.set(bar.time,bar);
  }
  const candles=[...bars.values()].sort((a,b)=>a.time-b.time);
  for(let i=1;i<candles.length;i++){
    if(shiftTime(candles[i-1].time*1000,interval)!==candles[i].time*1000)throw Error('历史区间不连续');
  }
  return {candles:candles.slice(0,limit),added:candles.length-rows.length,trimmed:candles.length>limit};
}
export function createPager({load,analyze,changed,visible,call}){
  let state;
  function reset(){state=undefined;}
  async function older(view){
    if(!visible() || !view.entry || state?.busy || state?.end)return;
    const s=state??={candles:view.entry.candles};
    const beforeMs=s.candles[0].time*1000;
    s.busy=true;s.error=null;changed();
    try{
      const page=view.source&&view.source!=='spot'
        ?await historyPage(view,view.interval,beforeMs,call)
        :await load({symbol:view.symbol,interval:view.interval,beforeMs});
      if(state!==s || !visible())return;
      if(page.symbol!==view.symbol || page.closedAtMs!==beforeMs)throw Error('历史页已变化');
      const next=prependHistory(s.candles,page.candles,view.interval);
      if(!next.added){s.end=true;return;}
      const result=view.source&&view.source!=='spot'?{macd:[]}:analyze(next.candles);
      Object.assign(s,{candles:next.candles,result,trimmed:s.trimmed||next.trimmed});
    }catch(e){s.error=String(e.message||e);}
    finally{ s.busy=false;if(state===s && visible())changed(); }
  }
  return {reset,older,get state(){return state;},restore(value){state=value;}};
}
