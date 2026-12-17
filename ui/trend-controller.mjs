import {floorTime,shiftTime} from './interval.mjs';
import { exchangeName } from './exchange.mjs';
const HOUR = 3_600_000;
const LIMIT = 800;

// One confirmed snapshot per pair/interval. Pending work belongs to its visible
// subscribers, so changing tabs can reuse a fetch without reviving a hidden view.
export function createSnapshotStore({fetchHistory, calculate, now = Date.now}) {
  const cache = new Map(), pending = new Map();
  const offsets = new Map();
  const exchangeNow = symbol => now() + (offsets.get(exchangeName({symbol})) ?? 0);
  const keyOf = (symbol, interval) => symbol + '/' + interval;
  function peek(symbol, interval = '1h') {
    const key = keyOf(symbol, interval), hit = cache.get(key);
    if (hit) { cache.delete(key); cache.set(key,hit); }
    return hit;
  }
  async function load(symbol, interval, active) {
    const key = keyOf(symbol, interval), previous = peek(symbol, interval);
    const after = previous?.result.gapBeforeMs ? undefined : previous?.closedAtMs;
    const batch = await fetchHistory(symbol, after, interval);
    if (!active()) return;
    const {serverTimeMs,closedAtMs,gapBeforeMs} = batch;
    if (batch.symbol !== symbol || !Number.isSafeInteger(closedAtMs) ||
        !Number.isSafeInteger(serverTimeMs) || floorTime(serverTimeMs,interval) !== closedAtMs ||
        (previous && closedAtMs < previous.closedAtMs)) throw Error('交易对或收盘时刻不匹配');
    offsets.set(exchangeName({symbol}), serverTimeMs - now());
    if (previous && closedAtMs === previous.closedAtMs) return previous;
    const incremental = after !== undefined && !gapBeforeMs;
    const first = batch.candles[0]?.time * 1000;
    if (incremental && first !== Math.max(after, shiftTime(closedAtMs,interval,-LIMIT))) {
      throw Error('新收盘的 K 线尚不完整');
    }
    const candles = (incremental ? [...previous.candles, ...batch.candles] : batch.candles).slice(-LIMIT);
    if (!candles.length || candles.some((c,i) => c.time * 1000 !== shiftTime(closedAtMs,interval,i-candles.length))) {
      throw Error('收盘数据不连续，请重试');
    }
    const result = await calculate(symbol, candles, closedAtMs, active, interval,batch.months);
    if (!active() || !result) return;
    if (gapBeforeMs) result.gapBeforeMs = gapBeforeMs;
    const entry = {closedAtMs, candles, result};
    cache.delete(key); cache.set(key, entry);
    if (cache.size > 8) cache.delete(cache.keys().next().value);
    return entry;
  }
  function read(symbol, interval, active, requiredClose = 0) {
    const key = keyOf(symbol, interval);
    const previous = peek(symbol, interval);
    if (previous && previous.closedAtMs >= Math.max(requiredClose, floorTime(exchangeNow(symbol),interval))) {
      return Promise.resolve(previous);
    }
    let job = pending.get(key);
    if (!job) {
      const subscribers = new Set([active]);
      job = {subscribers};
      pending.set(key, job);
      job.promise = load(symbol, interval, () => [...subscribers].some(check=>check()))
        .finally(()=>pending.delete(key));
    } else job.subscribers.add(active);
    return job.promise;
  }
  return {read, peek, exchangeNow};
}

export function createTrendController(options) {
  const {render, visible, windowVisible, schedule = setTimeout, cancel = clearTimeout,
    store = createSnapshotStore(options)} = options;
  let symbol, generation = 0, timer, inFlight = false;
  const current = id => id === generation && Boolean(symbol) && visible();
  function hide() {
    generation++;
    cancel(timer); timer = undefined; symbol = undefined; inFlight = false;
  }
  function arm(id, delay) {
    cancel(timer);
    timer = schedule(() => { if (current(id)) refresh(); }, Math.max(200, delay));
  }
  async function refresh() {
    const id = generation;
    if (!current(id) || inFlight) return;
    cancel(timer);
    const key = symbol, previous = store.peek(key);
    inFlight = true;
    try {
      if (windowVisible) {
        const visibleNow = await windowVisible();
        if (!current(id)) return;
        if (!visibleNow) { hide(); return; }
      }
      if (!previous || previous.closedAtMs + HOUR <= store.exchangeNow(key)) {
        render(previous ? {state:'stale',result:previous.result,message:'上次收盘分析 · 正在更新'} : {state:'loading'});
      }
      const entry = await store.read(key,'1h',()=>current(id));
      if (!current(id)) return;
      if (!entry) { hide(); return; }
      render({state:'ready', result:entry.result});
      arm(id, entry.closedAtMs + HOUR - store.exchangeNow(key) + 300);
    } catch (error) {
      if (!current(id)) return;
      render({state:previous ? 'stale' : 'failed', result:previous?.result,
        message:(previous ? '行情过期 · ' : '读取失败 · ') + String(error?.message || error)});
      arm(id, 30_000);
    } finally {
      if (id === generation) inFlight = false;
    }
  }
  function show(selected) {
    if (!visible()) { hide(); return; }
    if (symbol === selected) return;
    hide(); symbol = selected; refresh();
  }
  return {show, hide, retry:refresh};
}
