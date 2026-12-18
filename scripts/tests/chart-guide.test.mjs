import test from 'node:test';
import assert from 'node:assert/strict';
import {registry,restore} from '../../ui/chart/indicators/registry.mjs';
import {topics,groups,findTopics,parameters} from '../../ui/chart/guide/catalog.mjs';

test('合约说明可跨组检索，公开读数和私人账户分列',()=>{
  const entries=findTopics('合约');
  assert.deepEqual(entries.map(t=>t.id),['events','distribution','oi','ratio','funding','heatmap']);
  for(const word of ['清算热力图','本地估算','同列相对强度']){
    assert.ok(findTopics('工具',word).some(t=>t.id==='heatmap'));
  }
  assert.equal(findTopics('合约','持仓')[0].id,'account');
  assert.equal(findTopics('工具','持仓量')[0].id,'oi');
  assert.equal(findTopics('工具','多空人数比')[0].id,'ratio');
});

test('指南覆盖每个指标开关，同类均线共用一份说明',()=>{
  for(const {id,group,key} of registry.values()){
    const topic=topics.get(id);
    assert.ok(topic?.keys.includes(key),key);
    assert.equal(topic.group,group);
  }
  for(const topic of topics.values()){
    for(const key of ['title','purpose','meaning','example','tuning','caution'])assert.ok(topic[key]?.trim(),topic.id+' '+key);
    assert.ok(groups.includes(topic.group));
  }
  assert.deepEqual(findTopics('撑压线').map(t=>t.id),['swing','channel','zone','trend','pivot']);
  assert.deepEqual(findTopics('主图').map(t=>t.id),['supertrend','ma','ema','boll']);
  assert.ok(findTopics('工具').some(t=>t.id==='account'));
});

test('指南跨分组查找中英文名称、含义和别名，优先展示标题命中项',()=>{
  for(const [term,id] of [[' Super Trend ','supertrend'],['布林带','boll'],['标记价','market'],['金叉','conditions'],
    ['斐波那契','fib'],['macd','macd'],['持仓','account'],['RSI','rsi'],['MA 2','ma']]){
    assert.equal(findTopics('撑压线',term)[0]?.id,id,term);
  }
  assert.ok(findTopics('主图','压力').some(t=>t.id==='zone'));
  assert.deepEqual(findTopics('副图','xyzzy'),[]);
});

test('当前参数按独立行展示，指南读取不改变参数和启用状态',()=>{
  const items=restore({ma2:{version:1,on:false,params:{period:37}}});
  const before=structuredClone([...items].map(([key,{params,on}])=>[key,params,on]));
  const ma=topics.get('ma');
  assert.equal(parameters(ma,items,'ma2'),'MA 2 · 周期 37');
  assert.match(parameters(ma,items),/MA 1 · 周期 7.*MA 2 · 周期 37.*MA 3 · 周期 99/);
  assert.match(parameters(topics.get('zone'),items),/容差 0.2%/);
  assert.equal(parameters(topics.get('candles'),items),'');
  assert.equal(parameters(topics.get('volume'),items),'');
  assert.deepEqual([...items].map(([key,{params,on}])=>[key,params,on]),before);
});
