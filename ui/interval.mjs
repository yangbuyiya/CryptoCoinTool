const minutes={'1m':1,'5m':5,'15m':15,'30m':30,'1h':60,'4h':240,'1d':1440,'1w':10080};
export const intervals={'1m':'1 分钟','5m':'5 分钟','15m':'15 分钟','30m':'30 分钟',
  '1h':'1 小时','4h':'4 小时','1d':'日线','1w':'周线','1M':'月线'};
export function floorTime(ms,interval){
  if(!Object.hasOwn(intervals,interval))throw Error('不支持的 K 线周期');
  if(interval==='1M'){
    const d=new Date(ms);
    return Date.UTC(d.getUTCFullYear(),d.getUTCMonth(),1);
  }
  const offset=interval==='1w'?4*86400000:0, length=minutes[interval]*60000;
  return Math.floor((ms-offset)/length)*length+offset;
}
// Boundary timestamps are always milliseconds. Engine candles use opening seconds.
export function shiftTime(ms,interval,count=1){
  if(interval==='1M'){
    const d=new Date(ms);
    return Date.UTC(d.getUTCFullYear(),d.getUTCMonth()+count,1);
  }
  if(!Object.hasOwn(minutes,interval))throw Error('不支持的 K 线周期');
  return ms+minutes[interval]*60000*count;
}
