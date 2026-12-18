// Windows 调试版验收。测试只使用临时配置和模拟行情，不需要账户。
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { until, withDesktop } from './session.mjs';

const exe = resolve(process.argv[2] ?? 'src-tauri/target/debug/crypto-coin-tool.exe');
const profile = await mkdtemp(join(tmpdir(), 'tick-perpetual-'));
const settings = join(profile, 'settings.json');
const env = {
  CRYPTO_COIN_TOOL_TEST_CONFIG: settings,
  CRYPTO_COIN_TOOL_DEMO: '1',
  CRYPTO_COIN_TOOL_FAIL_NOTIFICATION: '1',
  CRYPTO_COIN_TOOL_ACCEPTANCE: 'visual',
};
const binance = { exchange: 'binance', base: 'BTC', quote: 'USDT', symbol: 'BTCUSDT' };
const okx = { ...binance, exchange: 'okx', symbol: 'BTC-USDT' };
const mark = 'okx:mark:BTC-USDT-SWAP', last = 'okx:last:BTC-USDT-SWAP';

async function check({ click, input, evaluate, invoke, command }) {
  const quote = (symbol, price, stale = false) => invoke('demo_quote', {symbol, price, stale});
  const wait = (expr, label) => until(() => evaluate(expr), label);
  const editorReady = () => wait('Math.abs(innerWidth-340)<=1 && Math.abs(innerHeight-404)<=1', '提醒编辑器尺寸');
  const has = (selector, text) => wait(`document.querySelector('${selector}')?.innerText.includes('${text}')`, text);
  const screenshot = async name => {
    if (!process.env.TICK_ALERT_SHOTS) return;
    const { data } = await command('Page.captureScreenshot');
    await writeFile(join(process.env.TICK_ALERT_SHOTS, name + '.png'), Buffer.from(data, 'base64'));
  };
  await quote(okx.symbol, '61000');
  await quote(mark, '66422.44');
  await quote(last, '68100');
  await click('#watchlist [data-symbol="BTC-USDT"] .quote-row');
  await click('#rules-tab');
  await click('#new-rule');
  await editorReady();
  await click('#rule-kind [data-kind="takeProfit"]');
  await has('#editor-direction', '≥');
  await click('#rule-market [data-market="perpetual"]');
  await has('#editor-source', '标记价');
  await has('#editor-price', '66,422.44');
  await click('#rule-side [data-side="short"]');
  await has('#editor-direction', '≤');
  await input('#rule-target', '65000');
  await has('#editor-price', '66,422.44');
  await screenshot('short-profit');
  await click('#submit-rule');
  await has('#rules .tier[data-source="okxMark"] .rule-price', '66,422.44');
  await has('#rules', '做空止盈');
  assert.deepEqual(await invoke('alert_prices', {symbol: binance.symbol}), {okxMark:null,okxLast:null});
  assert.deepEqual(await invoke('alert_prices', {symbol: okx.symbol}), {okxMark:'66,422.44',okxLast:null});
  await screenshot('short-list');

  await quote(okx.symbol, '62000');
  await quote(last, '62000');
  await quote(mark, '63000', true);
  assert.deepEqual(await invoke('alert_history'), []);
  assert.equal((await invoke('alert_prices', {symbol:okx.symbol})).okxMark, null);
  await quote(mark, '65000');
  await has('#rules', '已触发');
  const [tp] = await invoke('alert_history');
  assert.equal(tp.source, 'okxMark');
  assert.equal(tp.side, 'short');
  assert.equal(tp.comparison, 'atOrBelow');
  assert.equal(tp.recovered, true);
  await quote(last, '68100');
  await click('#new-rule');
  await editorReady();
  await click('#rule-kind [data-kind="stopLoss"]');
  await has('#editor-direction', '≤');
  await click('#rule-market [data-market="perpetual"]');
  await click('#rule-side [data-side="short"]');
  await has('#editor-direction', '≥');
  await click('#rule-basis [data-source="okxLast"]');
  await has('#editor-price', '68,100');
  await input('#rule-target', '68000');
  await has('#rule-preview', '68,100.00 ≥ 68,000');
  await click('#submit-rule');
  await has('#submit-rule', '仍然保存并触发');
  await screenshot('short-confirm');
  assert.equal((await invoke('alert_history')).length, 1);
  await click('#submit-rule');
  await has('#rules .tier[data-source="okxLast"]', '已触发');
  await click('#rules-history');
  await has('#history', '合约最新价');
  await has('#history', '做空止损价 ≥ 68,000');
  await has('#history', '做空止盈价 ≤ 65,000');
  await has('#history', '标记价');
  await screenshot('short-history');
  await click('#close-history');
  const row = '#rules .tier[data-id="1"]';
  await click(row + ' .tier-actions button:first-child');
  await editorReady();
  await has('#editor-heading', '编辑做空止盈价');
  await click('#rule-side [data-side="long"]');
  await has('#editor-direction', '≥');
  await click('#rule-basis [data-source="okxLast"]');
  await input('#rule-target', '69000');
  await click('#submit-rule');
  await has(row, '做多止盈价');
  await has(row, '标记价 做空止盈价 ≤ 65,000');
  await quote(last, '68900');
  await click(row + ' .tier-actions button:nth-child(2)');
  await has(row + ' .rule-price', '68,900.00');
  await has(row, '监测中');
  await quote(mark, '69100');
  assert.equal((await invoke('alert_history')).length, 2);
  assert.equal((await invoke('list_rules', {symbol:binance.symbol})).length, 0);
}

async function indicators({invoke,evaluate}){
  const hour=3600000,base=Math.floor(Date.now()/hour)*hour;
  const advance=(n,outage=false)=>invoke('demo_trend_feed',{clockMs:base+n*hour+10000,outage});
  const list=()=>invoke('indicator_list');
  const create=(symbol,owner)=>invoke('indicator_edit',{action:'save',id:0,revision:0,
    condition:{symbol,owner,kind:'ma',version:1,params:{fast:1,slow:2},up:true,interval:'1h'}});
  await advance(0);
  await invoke('demo_quote',{symbol:binance.symbol,price:'70000',stale:false});
  await invoke('edit_rule',{edit:{type:'add',symbol:binance.symbol,target:'60000',kind:'buy'}});
  await create(mark,okx.symbol);await create(last,okx.symbol);
  await create(mark,binance.symbol);
  const initial=await list();
  assert.equal(initial.rules.length,3);
  assert.ok(initial.rules.every(r=>r.active&&r.close===base));
  assert.equal(await invoke('demo_chart_state',{restore:false}),null);
  await invoke('demo_quote',{symbol:mark,price:'1',stale:false});
  assert.deepEqual((await list()).history,[]);
  for(const type of ['remove','add'])await invoke('edit_watchlist',{edit:{type,symbol:binance.symbol}});
  const detached=(await list()).rules.find(r=>r.condition.owner===binance.symbol);
  assert.equal(detached.active,false);
  await advance(40,true);
  await until(async()=> (await list()).rules[0].status.includes('中断'),'断流退避');
  await advance(40);
  await until(async()=> (await list()).history.filter(r=>r.delivery==='通知失败').length===2,'补齐标记价和成交价，保存通知失败记录');
  const {history}=await list();
  assert.ok(history.every(r=>r.recovered&&r.time>base&&r.time<=base+40*hour));
  assert.deepEqual(history.map(r=>r.condition.symbol).sort(),[last,mark]);
  assert.equal((await invoke('alert_history')).length,3);
  await advance(41);
  assert.equal((await list()).history.length,2);
  const first=history[0];
  const id=process.env.TICK_CHART_ID;
  if(id){
    execFileSync(exe,[id+'://record/i'+first.id+'/'+first.time],{windowsHide:true,timeout:10000,env:{...process.env,...env}});
    await until(()=>evaluate("document.querySelector('#history [aria-current=true]')?.dataset.record==='i"+first.id+"-"+first.time+"'"),'指标通知定位');
  }
  await invoke('indicator_edit',{action:'enable',id:detached.id,revision:detached.revision});
  const newer=(await list()).rules.find(r=>r.id===detached.id);
  assert.equal(newer.close,base+41*hour);
  await assert.rejects(invoke('indicator_edit',{action:'delete',id:detached.id,revision:detached.revision}));
  await invoke('indicator_edit',{action:'delete',id:newer.id,revision:newer.revision});
  assert.equal((await list()).rules.length,2);
}

try {
  const original = JSON.stringify({
    version:3, watchlist:[binance,okx], rules:[], history:[], nextRuleId:1, window:{},
  });
  await writeFile(settings, original);
  await withDesktop(exe, profile, env, check);
  assert.equal(JSON.parse(await readFile(settings)).version, 4);
  assert.equal(JSON.parse(await readFile(join(profile,'settings.v3.bak'))).version, 3);
  await withDesktop(exe, profile, env, async ({invoke}) => {
    assert.deepEqual((await invoke('alert_history')).map(r => [r.source,r.side,r.comparison]), [
      ['okxLast','short','atOrAbove'], ['okxMark','short','atOrBelow'],
    ]);
    const rules = await invoke('list_rules',{symbol:okx.symbol});
    assert.deepEqual(rules.map(r => r.status), ['enabled','triggered']);
    assert.equal(rules[0].side,'long');
    assert.equal(rules[0].source,'okxLast');
    await invoke('demo_quote',{symbol:last,price:'69000',stale:false});
    const [trigger] = await invoke('alert_history');
    assert.equal(trigger.ruleId,1);
    assert.equal(trigger.side,'long');
    assert.equal(trigger.price,'69000');
  });
  await withDesktop(exe,profile,env,indicators);
  await withDesktop(exe,profile,env,async({invoke})=>{
    const data=await invoke('indicator_list');
    assert.equal(data.history.length,2);assert.ok(data.rules.every(r=>!r.active));
  });
  console.log('永续多空、标记价与最新价隔离、即时触发确认、指标收盘、过期恢复和重启验证通过');
} finally {
  await rm(profile, {recursive:true, force:true, maxRetries:5});
}
