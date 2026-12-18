import test from 'node:test';
import assert from 'node:assert/strict';
import {accountTarget} from '../../ui/account-controller.mjs';
import {chartAccess,chartItems,groupItems} from '../../ui/chart/account/model.mjs';
import {createSubscriber} from '../../ui/chart/account/subscriber.mjs';

const view = { ownerSymbol:'BTCUSDT', symbol:'okx:mark:BTC-USDT-SWAP', source:'okxMark', entry:{}, state:'ready', interval:'1h' };
const prefs = { enabled:true, entry:true, pnl:true, orders:true };
const position = { direction:'long', avgPx:'123', upl:'12', ccy:'USDT', estimated:true, mgnMode:'cross' };

test('账户图层仅匹配正常展示的实时 OKX 永续图，可独立于小窗摘要选择类别', () => {
  assert.equal(accountTarget({visible:true,panel:'chart',mode:'default',chart:true,summary:false}),'chart');
  for (const options of [{visible:false},{panel:'editor'},{mode:'strip'},{chart:false}]) {
    assert.equal(accountTarget({visible:true,panel:'chart',mode:'default',chart:true,...options}),'');
  }
  assert.equal(chartAccess(view,true,prefs),undefined);
  assert.equal(chartAccess(view,false,{...prefs,enabled:false}),undefined);
  assert.equal(chartAccess(view,false,{enabled:true}),undefined);
  for (const options of [{symbol:'BTCUSDT',source:'spot'},{symbol:'okx:mark:BTC-USDT-270326'},{source:'okxLast'},{state:'failed'}]) {
    assert.equal(chartAccess({...view,...options},false,prefs),undefined);
  }
  const access = chartAccess(view,false,prefs);
  assert.deepEqual(access.pages,['positions','orders','algos']);
  assert.deepEqual(chartAccess(view,false,{enabled:true,liquidation:true}).pages,['positions']);
  assert.deepEqual(chartAccess(view,false,{enabled:true,tp:true}).pages,['orders','algos']);
  assert.notEqual(access.key,chartAccess({...view,ownerSymbol:'BTC-USDT'},false,prefs).key);
});

test('净仓与双向、分批及无固定触发价，密集价签不丢明细也不伪造水平线', () => {
  const items = chartItems('positions',[position,{...position,direction:'short',liqPx:'210',avgPx:'121',estimated:false}]);
  assert.equal(items.length,3);
  assert.match(items[0].text,/多仓 · 全仓 · 均价 123 · 估算浮盈亏 \+12 USDT/);
  assert.match(items[1].text,/空仓 · 全仓 · 均价 121 · 浮盈亏/);
  const orders = chartItems('algos',[{posSide:'net',side:'sell',plans:[
    {category:'tp',label:'止盈 · 指数价 120 · 市价',price:'120'},
    {category:'sl',label:'触发比例 5%',price:''},
  ]}]);
  assert.match(orders[0].text,/卖出 · 净仓/);
  assert.equal(orders[1].price,null);
  const groups = groupItems([...items,...orders],{low:100,high:140,y:p=>140-p});
  assert.equal(groups.length,1);
  assert.deepEqual(groups[0].items.map(i=>i.price),[123,121,120]);
});

test('过期 15 秒只隐藏失效分类，心跳不能恢复旧数据，切换后丢弃迟到回调', () => {
  let stamp=0, send, latest;
  const jobs=new Map();
  const clock={
    setTimeout(fn,ms){jobs.set(fn,ms+stamp);return fn;},
    clearTimeout(fn){jobs.delete(fn);},
    advance(ms){stamp+=ms;for(const [fn,at] of jobs)if(at<=stamp){jobs.delete(fn);fn();}},
  };
  const native={Channel:class{},async invoke(name,payload){
    if(name==='account_chart_stream') {
      assert.equal(payload.instrument,'BTC-USDT-SWAP');
      assert.equal(payload.token,6);
      send=payload.onUpdate.onmessage;
    }
  }};
  const subscriber=createSubscriber(chartAccess(view,false,prefs),native,(items,status)=>{latest={items,status};},clock);
  subscriber.start(6);
  send({page:'positions',update:{state:'live',rows:[position]}});
  send({page:'algos',update:{state:'live',rows:[]}});
  clock.advance(10000);
  send({page:'orders',update:{state:'live',rows:[{side:'sell',px:'104',remaining:'2',plans:[]}]}});
  assert.equal(latest.items.length,2);
  clock.advance(4999);
  assert.equal(latest.items.length,2);
  clock.advance(1);
  assert.equal(latest.items.length,1);
  assert.match(latest.status,/非最新/);
  send({page:'positions',update:{state:'live'}});
  assert.equal(latest.items.length,1);
  send({page:'positions',update:{state:'live',rows:[position]}});
  assert.equal(latest.items.length,2);
  send({page:'orders',update:{state:'stale'}});
  assert.equal(latest.items.length,1);
  subscriber.stop();
  assert.equal(jobs.size,0);
  send({page:'positions',update:{state:'live',rows:[position]}});
  assert.equal(latest.items,undefined);
});
