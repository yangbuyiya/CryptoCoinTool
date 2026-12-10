const HOUR = 3_600_000;
const LIMIT = 800;

// Each entry contains one symbol's contiguous 1h history and its last computed close.
export function createTrendController({fetchHistory, calculate, render, visible, windowVisible,
  now = Date.now, schedule = setTimeout, cancel = clearTimeout}) {
  const cache = new Map();
  let symbol, generation = 0, timer, inFlight = false, offset = 0;
  const exchangeNow = () => now() + offset;
  const current = id => id === generation && symbol && visible();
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
    const key = symbol, previous = cache.get(key);
    const expected = Math.floor(exchangeNow() / HOUR) * HOUR;
    if (previous && previous.closedAtMs >= expected) {
      render({state:'ready', result:previous.result});
      arm(id, previous.closedAtMs + HOUR - exchangeNow() + 300); return;
    }
    inFlight = true;
    try {
      // WebView visibility and native resize events can arrive after a close timer.
      if (windowVisible) {
        const visibleNow = await windowVisible();
        if (!current(id)) return;
        if (!visibleNow) { hide(); return; }
      }
      render(previous ? {state:'stale', result:previous.result, message:'上次收盘分析 · 正在更新'} : {state:'loading'});
      // Retry the full exchange history on the next close after a known gap.
      const after = previous?.result.gapBeforeMs ? undefined : previous?.closedAtMs;
      const batch = await fetchHistory(key, after);
      if (!current(id)) return;
      if (batch.symbol !== key || !Number.isSafeInteger(batch.closedAtMs) ||
          Math.floor(batch.serverTimeMs / HOUR) * HOUR !== batch.closedAtMs ||
          (previous && batch.closedAtMs < previous.closedAtMs)) throw Error('交易对或收盘时刻不匹配');
      offset = batch.serverTimeMs - now();
      let entry = previous;
      if (!entry || batch.closedAtMs !== previous.closedAtMs) {
        const first = batch.candles[0]?.time * 1000;
        const incremental = after !== undefined && !batch.gapBeforeMs;
        if (incremental && first !== Math.max(after, batch.closedAtMs - LIMIT * HOUR)) {
          throw Error('新收盘的小时 K 线尚不完整');
        }
        const candles = incremental ? [...previous.candles, ...batch.candles].slice(-LIMIT) : batch.candles;
        const result = await calculate(key, candles, batch.closedAtMs, () => Boolean(current(id)));
        if (!current(id)) return;
        if (!result) { hide(); return; }
        if (batch.gapBeforeMs) result.gapBeforeMs = batch.gapBeforeMs;
        entry = {closedAtMs:batch.closedAtMs, candles, result};
        cache.delete(key); cache.set(key, entry);
        if (cache.size > 8) cache.delete(cache.keys().next().value);
      }
      render({state:'ready', result:entry.result});
      arm(id, entry.closedAtMs + HOUR - exchangeNow() + 300);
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
