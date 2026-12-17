// 仅在对应面板可见时启动。一次查询结束后再计时，切换条件时丢弃未返回的旧报价。
export function pricePoller(read, render, intervalMs) {
  let timer, revision = 0;
  function stop() {
    clearTimeout(timer);
    revision++;
  }
  function start(params, delayMs = 0) {
    stop();
    const current = revision;
    async function poll() {
      let result;
      try { result = await read(params); }
      catch { result = null; } // 不沿用过期价格，保存时由后端报告具体错误。
      if (current !== revision) return;
      render(result);
      timer = setTimeout(poll, intervalMs);
    }
    timer = setTimeout(poll, delayMs);
  }
  return { start, stop };
}
