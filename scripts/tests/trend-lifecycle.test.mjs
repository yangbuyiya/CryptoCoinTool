import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createTrendController} from '../../ui/trend-controller.mjs';
const H = 3_600_000, tick = () => new Promise(resolve => setImmediate(resolve));
function harness(windowVisible) {
  let clock = 20 * H + 4000, visible = true, timer, renders = [], calls = [], calculations = [];
  const controller = createTrendController({now:()=>clock, visible:()=>visible, windowVisible,
    schedule:callback=>{timer=callback; return callback}, cancel:()=>{timer=null},
    fetchHistory:(key,after)=>new Promise((resolve,reject)=>calls.push({key,after,resolve,reject})),
    calculate:(key, bars, close)=>{calculations.push(key); return {key, close, n:bars.length}},
    render:view=>renders.push(view)});
  return {controller, calls, renders, calculations,
    step(hours){clock+=hours*H; timer?.()}, hide(){visible=false;controller.hide()}, show(key){visible=true;controller.show(key)},
    respond(index, count=2){const request=calls[index], end=Math.floor(clock/H)*H;
      request.resolve({symbol:request.key, serverTimeMs:clock, closedAtMs:end,
        candles:Array.from({length:count},(_,i)=>({time:(end-(count-i)*H)/1000}))})}};
}
test('reuses one close, pauses hidden, incrementally fills missed hours and retries a stale result',async()=>{
  const h=harness(); h.show('ETH'); h.respond(0); await tick(); h.hide(); h.show('ETH');
  assert.equal(h.calls.length,1); assert.equal(h.calculations.length,1);
  h.hide(); h.step(2); assert.equal(h.calls.length,1); h.show('ETH');
  assert.equal(h.calls[1].after,20*H); h.calls[1].reject('offline');await tick();
  assert.equal(h.renders.at(-1).state,'stale');assert.equal(h.renders.at(-1).result.close,20*H);
  h.controller.retry();h.respond(2);await tick();
  assert.deepEqual(h.renders.at(-1).result,{key:'ETH',close:22*H,n:4});
  h.step(1);assert.equal(h.calls.length,4);h.controller.retry();assert.equal(h.calls.length,4);
  h.hide();h.respond(3,1);await tick();assert.equal(h.calculations.length,2);
});
test('old symbol cannot render or calculate after a switch; initial error can retry',async()=>{
  const h=harness();h.show('BTC');h.show('ETH');h.respond(0);await tick();
  assert.deepEqual(h.calculations,[]);h.calls[1].reject('offline');await tick();assert.equal(h.renders.at(-1).state,'failed');
  h.controller.retry();h.respond(2);await tick();assert.deepEqual(h.calculations,['ETH']);
});

test('a gap starts a new contiguous sample and the next close repairs from full history',async()=>{
  const h=harness(); h.show('ETH'); h.respond(0); await tick();
  h.step(3);
  h.calls[1].resolve({symbol:'ETH',serverTimeMs:23*H+4000,closedAtMs:23*H,
    gapBeforeMs:22*H,candles:[{time:22*H/1000}]});
  await tick();
  assert.deepEqual(h.renders.at(-1).result,{key:'ETH',close:23*H,n:1,gapBeforeMs:22*H});
  h.step(1);assert.equal(h.calls[2].after,undefined);h.respond(2,6);await tick();
  assert.deepEqual(h.renders.at(-1).result,{key:'ETH',close:24*H,n:6});
});

test('a native minimize that precedes the resize event prevents work at the next close',async()=>{
  let nativeVisible = true;
  const h = harness(async () => nativeVisible);
  h.show('ETH'); await tick(); h.respond(0); await tick();
  nativeVisible = false;
  h.step(1); await tick();
  assert.equal(h.calls.length,1);
  assert.equal(h.calculations.length,1);
  nativeVisible = true;
  h.show('ETH'); await tick(); h.respond(1,1); await tick();
  assert.equal(h.calls.length,2);
  assert.equal(h.calculations.length,2);
});
