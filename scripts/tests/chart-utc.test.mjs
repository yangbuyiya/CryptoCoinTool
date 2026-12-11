import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {floorTime,shiftTime} from '../../ui/interval.mjs';
const cases=JSON.parse(readFileSync(new URL('../fixtures/chart-utc.json',import.meta.url)));
test('UTC exchange boundaries match Rust and engine seconds',()=>{
  for(const [key,at,start,end] of cases){
    const open=floorTime(Date.parse(at),key);
    assert.equal(open,Date.parse(start));
    const seconds=open/1000;
    assert.equal(shiftTime(seconds*1000,key),Date.parse(end));
    assert.equal(shiftTime(Date.parse(end),key,-1),open);
  }
  assert.throws(()=>floorTime(0,'2h'));
});
