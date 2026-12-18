import {test} from 'node:test';
import assert from 'node:assert/strict';
import {binReading,drawProfile,profileSummary,volumeUnit} from '../../ui/chart/renderers/profile.mjs';

const profile=[{low:90,high:100,volume:12},{low:100,high:110,volume:3}];
const output={profile,poc:0};
const geom={main:150,right:490,reserve:90,y:p=>600-5*p};

test('VPVR uses base currency for both spot markets, contracts for OKX last and no unit for mark',()=>{
  for(const symbol of ['BTCUSDT','BTC-USDT'])assert.equal(volumeUnit({symbol,source:'spot'}),'BTC');
  assert.equal(volumeUnit({ownerSymbol:'ETH-USDT',source:'okxLast'}),'张');
  assert.equal(volumeUnit({ownerSymbol:'ETH-USDT',source:'okxMark'}),'');
  assert.deepEqual(binReading(profile,0,'BTC'),{range:'90–100',volume:'12 BTC',share:'80.00%'});
  assert.match(profileSummary(output,'张'),/最大档 ≈ 12 张 · 80.00%/);
});

test('zero volume, a flat viewport and tiny prices keep correct amounts and boundaries',()=>{
  assert.equal(profileSummary({profile:[],poc:null,reason:'无收盘'},'BTC'),'VPVR · 无收盘');
  const empty=[{low:2,high:2,volume:0}];
  assert.equal(binReading(empty,0,'张').share,'—');
  assert.equal(drawProfile(null,null,{profile:empty,poc:null},geom,'张'),undefined);
  const flat=[{low:2,high:2,volume:1e-10}];
  assert.equal(profileSummary({profile:flat,poc:0},'BTC'),'VPVR 1 档 · 最大档 ≈ 0.0000000001 BTC · 100.00% @ 2');
  const tiny=binReading([{low:.00000001,high:.00000002,volume:1e-9},...profile],0,'BTC');
  assert.equal(tiny.share,'<0.01%');
  assert.equal(tiny.range,'0.000000010–0.000000020');
});

test('VPVR hover respects reserved plan area, bin edges, highest price and pointer exit',()=>{
  const nodes=[];
  function svg(parent,tag,attrs){
    const n={parent,tag,attrs,remove(){this.removed=true;},setAttribute(k,v){attrs[k]=v;}};
    nodes.push(n);return n;
  }
  const hover=drawProfile(null,svg,output,geom,'张');
  const tip=()=>nodes.find(n=>n.tag==='g'&&!n.removed);
  assert.equal(nodes.find(n=>n.attrs['data-vpvr-label']===0).textContent,'最大 ≈ 12 张');
  hover(401,90);assert.equal(tip(),undefined);
  hover(395,geom.y(90));assert.equal(tip().attrs['data-vpvr-tip'],0);
  hover(395,geom.y(100));assert.equal(tip().attrs['data-vpvr-tip'],1);
  assert.ok(nodes.some(n=>n.parent===tip()&&n.textContent?.includes('3 张  ·  20.00%')));
  hover(395,geom.y(110));assert.equal(tip().attrs['data-vpvr-tip'],1);
  hover();assert.equal(tip(),undefined);
  hover(280,100);assert.equal(tip(),undefined);
});
