import test from 'node:test';
import assert from 'node:assert/strict';
import {definitions} from '../../ui/chart/indicators/registry.mjs';
import {diagram} from '../../ui/chart/guide/diagrams.mjs';

function mockSvg(t){
  const original=globalThis.document;
  globalThis.document={createElementNS(ns,tag){
    assert.equal(ns,'http://www.w3.org/2000/svg');
    assert.match(tag,/^(svg|path|text|circle|rect|g)$/);
    return {tag,children:[],attrs:{},append(el){this.children.push(el);},setAttribute(k,v){
      assert.doesNotMatch(v,/NaN|Infinity|undefined|javascript:/);
      this.attrs[k]=v;
    }};
  }};
  t.after(()=>{if(original)globalThis.document=original;else delete globalThis.document;});
}

test('every indicator, candles and Fibonacci have static SVG examples',t=>{
  mockSvg(t);
  for(const id of new Set([...definitions.map(spec=>spec.id),'candles','fib'])){
    const svg=diagram(id);
    assert.equal(svg?.attrs.viewBox,'0 0 336 82',id);
    assert.ok(svg.children.some(c=>c.tag==='text'&&c.textContent),id);
  }
  assert.equal(diagram('unknown'),null);
  assert.equal(diagram('constructor'),null);
});

test('support examples distinguish confirmation, rolling ranges, bands and projections',t=>{
  mockSvg(t);
  const strokes=(id,dash)=>diagram(id).children.filter(el=>el.attrs['stroke-dasharray']===dash).map(el=>el.attrs.d);
  assert.deepEqual(strokes('swing','none'),['M82 12H264','M152 70H264']);
  const channel=strokes('channel','5 3');
  assert.equal(channel.length,2);
  for(const d of channel)assert.match(d,/^M54 .*H264V/);
  assert.equal(strokes('zone','2 2').length,4);
  assert.equal(diagram('zone').children.filter(c=>c.tag==='rect').length,2);
  const trend=strokes('trend','9 3 2 3');
  assert.match(trend[0],/^M166 .*L264 /);
  assert.match(trend[1],/^M208 .*L264 /);
});
