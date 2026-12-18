// Windows 调试版验收。若已运行正式版，请使用不同 identifier 构建后传入 exe 路径。
import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { until, withDesktop } from './session.mjs';

assert.equal(process.platform, 'win32', '此脚本需要 Windows WebView2 和调试版的模拟通知');
const exe = resolve(process.argv[2] ?? 'src-tauri/target/debug/crypto-coin-tool.exe');
const profile = await mkdtemp(join(tmpdir(), 'tick-dual-'));
const settings = join(profile, 'settings.json');
const env = {
  CRYPTO_COIN_TOOL_TEST_CONFIG: settings,
  CRYPTO_COIN_TOOL_DEMO: '1',
  CRYPTO_COIN_TOOL_FAIL_NOTIFICATION: '1',
  // Release 会拒绝启动，调试版则定期向币安 BTC 注入 65,123.45。
  CRYPTO_COIN_TOOL_ACCEPTANCE: 'visual',
};
const binance = { exchange: 'binance', base: 'BTC', quote: 'USDT', symbol: 'BTCUSDT' };
const okx = { ...binance, exchange: 'okx', symbol: 'BTC-USDT' };

async function check({ click, input, evaluate, invoke }) {
  const wait = (expr, name) => until(() => evaluate(expr), name);
  const select = async (id, value) => {
    await wait(`!!document.querySelector('#${id}:enabled option[value="${value}"]')`, id);
    await evaluate(`(() => {
      const select = document.getElementById('${id}');
      select.value = '${value}';
      select.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
  };
  const quote = (price, stale = false) => invoke('demo_quote', { symbol: okx.symbol, price, change: '-1', stale });
  const rules = pair => invoke('list_rules', { symbol: pair.symbol });
  await invoke('demo_window_state');
  assert.equal(await invoke('market_source'), 'binance');
  await click('#open-settings');
  await click('#menu-general');
  await select('market-source', 'okx');
  await until(async () => await invoke('market_source') === 'okx', '保存默认行情来源');
  await click('#settings-dialog [data-close]');
  await click('#open-search');
  await wait("document.querySelector('#market-exchange').value === 'okx'", '默认搜索 OKX');
  await select('market-exchange', 'binance');
  await input('#market-search', 'btc/usdt');
  await wait("!!document.querySelector('#search-results button:disabled')", '币安 BTC 已添加');
  await select('market-exchange', 'okx');
  await input('#market-search', 'BTC-USDT');
  await click('#search-results button:enabled');
  await wait("document.querySelectorAll('#managed-pairs li').length === 2", '同时保留两个 BTC');
  assert.deepEqual(await invoke('list_watchlist'), [binance, okx]);
  await click('#search-dialog [data-close]');

  await quote('65125.67');
  for (const [pair, source, price] of [[binance, 'Binance', '65,123.45'], [okx, 'OKX', '65,125.67']]) {
    const row = `#watchlist [data-symbol="${pair.symbol}"]`;
    await wait(`document.querySelector('${row} .quote-price')?.textContent === '${price}'`, source + ' 独立报价');
    assert.ok(await evaluate(`document.querySelector('${row} .quote-age').innerText.includes('${source}')`));
    const edit = { type: 'add', symbol: pair.symbol, kind: 'buy', target: '65000' };
    assert.equal((await invoke('edit_rule', { edit })).status, 'saved');
  }
  await click('#watchlist [data-symbol="BTC-USDT"] .quote-row');
  await click('#trend-tab');
  await wait("document.querySelector('#trend-content small')?.textContent === 'OKX 现货 · USDT'", 'OKX 趋势');
  await click('#chart-tab');
  const chart = (source, price) => wait(`document.querySelector('#chart-source')?.textContent === '${source} 现货 · USDT'
    && document.querySelector('#chart-price').textContent === '${price}'
    && document.querySelectorAll('#chart-plot [data-time]').length > 20`, source + ' K 线');
  await chart('OKX', '65,125.67');
  const swap=async (mark)=>{
    const source=mark?'标记价':'合约最新价',price=mark?'110.11':'120.12';
    await wait(`document.querySelector('#chart-source').textContent.includes('BTC-USDT-SWAP · ${source}')
      && document.querySelector('#chart-price').textContent==='${price}'
      && !!document.querySelector('#chart-readout em')
      && document.querySelectorAll('#chart-plot [data-time]').length>20`,source);
    assert.equal(await evaluate("document.querySelector('#chart-change').textContent"),'—');
    assert.equal(await evaluate("document.querySelector('#chart-volume').disabled"),mark);
    assert.equal(await evaluate("document.querySelector('#chart-layers input[name=plans]').disabled"),true);
    assert.equal(await evaluate("document.querySelectorAll('#chart-plot [data-level],#chart-plot [data-turn],#chart-plot [data-structure]').length"),0);
  };
  const layers=await invoke('chart_layers');
  const sample=await evaluate(`(async()=>{
    const {analyzeHistory}=await import('./generated/trend-engine.mjs');
    const {candles}=await window.__TAURI__.core.invoke('hourly_history',{symbol:'BTC-USDT',interval:'1h'});
    const bars=candles.slice(-64);
    return {bars,expected:analyzeHistory(bars).macd};
  })()`);
  for(const volume of [true,false]){
    const result=await invoke('chart_calculate',{
      series:'okx:'+(volume?'last':'mark')+':BTC-USDT-SWAP',interval:'1h',volume,
      bars:sample.bars.map(b=>({...b,volume:volume?b.volume:null})),
      daily:[],history:true,visible:[0,64],
      requests:[{id:'macd',key:'macd',version:1,params:{fast:12,slow:26,signal:9}}]
    });
    assert.equal(sample.expected.length,64);
    for(const [i,row] of sample.expected.entries())for(const key of ['dif','dea','hist']){
      const value=result.macd.series[key][i];
      assert.ok(Number.isFinite(value)&&Math.abs(value-row[key])<1e-10,'MACD 对照 '+key+' '+i);
    }
  }
  await select('chart-market','okxMark');
  await swap(true);
  await select('chart-pair', binance.symbol);
  await wait("document.querySelector('#chart-market option[value=spot]').textContent.includes('Binance')",'币安自选关联相同永续');
  await swap(true);
  await click('#chart-focus');
  await select('chart-market','okxLast');
  await swap(false);
  await click('#chart-focus');
  await swap(true);
  await select('chart-market','spot');
  await chart('Binance', '65,123.45');
  assert.deepEqual(await invoke('chart_layers'),layers);
  assert.equal(await invoke('market_source'),'okx');
  assert.equal(await evaluate("document.querySelector('#chart-volume').disabled"),false);
  assert.equal(await evaluate("document.querySelector('#chart-layers input[name=plans]').disabled"),false);
  await click('#trend-tab');
  await wait("document.querySelector('#trend-content small')?.textContent === 'Binance 现货 · USDT'", '切换后币安趋势');
  await click('#rule-dialog [data-close]');

  await quote('64999', true);
  assert.deepEqual((await invoke('quote_snapshot')).map(r => r.connection), ['live', 'offline']);
  assert.deepEqual(await invoke('alert_history'), []);
  await quote('64999');
  assert.equal((await rules(binance))[0].status, 'enabled');
  assert.equal((await rules(okx))[0].status, 'triggered');
  const history = await invoke('alert_history');
  assert.deepEqual(history.map(r => r.pair), [okx]);
  assert.equal(history[0].delivery, 'failed');
}

try {
  await writeFile(settings, JSON.stringify({
    version: 3, watchlist: [binance], rules: [], history: [], nextRuleId: 1, window: {},
  }));
  await withDesktop(exe, profile, env, check);
  await withDesktop(exe, profile, env, async ({ invoke }) => {
    assert.equal(await invoke('market_source'), 'okx');
    assert.deepEqual(await invoke('list_watchlist'), [binance, okx]);
    assert.deepEqual((await invoke('alert_history')).map(r => r.pair), [okx]);
  });
  console.log('双交易所默认来源、同币自选、独立报价与提醒、趋势和 K 线切换、重启恢复通过');
} finally {
  await rm(profile, { recursive: true, force: true, maxRetries: 5 });
}
