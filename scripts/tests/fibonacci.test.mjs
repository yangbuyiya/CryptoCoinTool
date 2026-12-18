import assert from 'node:assert/strict';
import test from 'node:test';
import {anchorPosition,complete,hitAnchor,pickPoint,ratios,readLines,retrace,validLevels} from '../../ui/chart/drawings/model.mjs';
import {fileStore} from '../../ui/chart/controls.mjs';

const start={time:3600,price:100},end={time:7200,price:120};
const line={id:'swing',start,end,hidden:false,ratios:[...ratios]};
const geom={x:i=>10+i*20,y:p=>15+(125-p)*2,right:108,reserve:0,main:100,high:125,range:35,step:20};
const frame={geom,view:{interval:'1h'},rows:[0,3600,7200,10800,14400].map(time=>({time}))};

test('回撤使用终点减去价差，支持双向和独立比例',()=>{
  const opposite={...line,start:end,end:start};
  assert.deepEqual([0,38.2,50,100].map(r=>retrace(line,r)),[120,112.36,110,100]);
  assert.deepEqual([0,38.2,50,100].map(r=>retrace(opposite,r)),[100,107.64,110,120]);
  assert.equal(complete(line),true);
  assert.equal(complete({start}),false);
  assert.equal(complete({...line,end:{...end,price:start.price}}),false);
  for(const values of [[],[50,50],[NaN],[-1],[101],['10'],Array.from({length:17},(_,i)=>i)]){
    assert.equal(validLevels(values),false);
  }
  assert.equal(validLevels([0,12.7,50,67,100]),true);
});

test('点击与拖动按时间和价格保存，隐藏锚点与副图不会截获事件',()=>{
  assert.deepEqual(pickPoint(frame,32,65),start);
  assert.deepEqual(pickPoint(frame,50,25),end);
  assert.equal(pickPoint(frame,115,20),null);
  assert.equal(pickPoint(frame,12,122),null);
  assert.equal(hitAnchor(frame,[line],32,65).key,'start');
  assert.equal(hitAnchor(frame,[line],50,24).key,'end');
  assert.equal(hitAnchor(frame,[line],46,40),undefined);
  assert.equal(hitAnchor(frame,[{...line,hidden:true}],50,25),undefined);
});

test('分页、放大和换周期按绝对时间重新定位，闰月使用实际天数',()=>{
  assert.deepEqual(anchorPosition(frame,start),{x:30,y:65});
  const moved={...frame,rows:frame.rows.slice(1)};
  assert.deepEqual(anchorPosition(moved,start),{x:10,y:65});
  assert.deepEqual(anchorPosition({...frame,geom:{...geom,x:i=>10+i*50}},start),{x:60,y:65});
  assert.deepEqual(anchorPosition({...frame,view:{interval:'4h'}},start),{x:15,y:65});
  const t=Date.UTC(2024,0,1)/1000;
  const month={geom,view:{interval:'1M'},rows:[{time:t}]};
  const mid={time:Date.UTC(2024,1,15,12)/1000,price:120};
  assert.deepEqual(anchorPosition(month,mid),{x:40,y:25});
  assert.equal(hitAnchor(moved,[{...line,start:{...start,time:0}}],9,65),undefined);
});

test('本机记录按市场隔离，隐藏、删除与重启不串图',async()=>{
  const mark='okx:mark:BTC-USDT-SWAP',last='okx:last:BTC-USDT-SWAP';
  const points=readLines({BTCUSDT:[line],[mark]:[{...line,hidden:true,ratios:[50]}]});
  const saved=[];
  const store=fileStore('drawings',async(name,{kind,data})=>{
    assert.equal(name,'chart_file');assert.equal(kind,'drawings');
    if(data)saved.push(data);
    return saved.at(-1);
  },error=>assert.equal(error,''));
  const first=store.save(Object.fromEntries(points));
  points.delete('BTCUSDT');
  await Promise.all([first,store.save(Object.fromEntries(points))]);
  const restart=readLines(await store.read());
  assert.equal(saved[0].BTCUSDT[0].hidden,false);
  assert.equal(restart.has('BTCUSDT'),false);
  assert.equal(restart.has(last),false);
  assert.equal(restart.get(mark)[0].hidden,true);
  assert.deepEqual(restart.get(mark)[0].ratios,[50]);
});

test('错误、缺失与半成品记录不静默覆盖已保存文件',async()=>{
  for(const raw of [null,[],{x:null},{x:[null]},{x:[{start,end}]},{x:[line,line]},
    {x:[{...line,ratios:[-4]}]},{x:[{...line,start:{...start,price:NaN}}]}]){
    assert.throws(()=>readLines(raw),/保留原件/);
  }
  const errors=[];
  const store=fileStore('drawings',async()=>{throw Error('只读');},error=>errors.push(error));
  await store.save({BTCUSDT:[line]});
  assert.deepEqual(errors,['只读']);
})
