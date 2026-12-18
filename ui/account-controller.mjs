// Rust 负责订阅、重连和快照校准。这里仅管理当前视图、心跳超时和手动刷新。
const STALE_AFTER = 15000;

export function createAccountFeed({ subscribe, requestRefresh, render, onClosed, clock = globalThis, now = Date.now }) {
  let active, expiry, refreshDeadline;

  function stop() {
    clock.clearTimeout(expiry);
    clock.clearTimeout(refreshDeadline);
    // 即使旧通道的最后一条消息仍在 IPC 队列中，也不再持有仓位或委托。
    if (active) active.rows = null;
    active = undefined;
  }

  function stale(page, message, expired = false) {
    if (active !== page) return;
    clock.clearTimeout(expiry);
    clock.clearTimeout(refreshDeadline);
    Object.assign(page, { state: 'stale', busy: false, error: message, expired });
    render(page);
  }

  function watch(page) {
    clock.clearTimeout(expiry);
    expiry = clock.setTimeout(() => stale(page, '未收到最新账户数据，请重试', true), STALE_AFTER);
  }

  function closed(page, message) {
    if (active !== page) return;
    stop();
    onClosed(message);
  }

  function receive(page, { state, rows, message, estimated }) {
    if (active !== page) return;
    if (state === 'closed') return closed(page, message);
    if (state === 'stale') return stale(page, message || '账户数据不完整，请重试');
    if (!Array.isArray(rows)) {
      if (state === 'live') {
        // 心跳只能续期当前实时列表。超时恢复后，等新的完整列表再解除遮蔽。
        if (page.expired) return refresh();
        if (page.state === 'live') watch(page);
        return;
      }
      if (page.state === 'stale') return;
    } else {
      clock.clearTimeout(refreshDeadline);
      // 顶层 estimated 表示这一批里有估算项。逐行标注时，未标注的仍是交易所数值。
      if (estimated && rows.some(row => row.estimated === true)) {
        rows = rows.map(row => row.estimated == null ? { ...row, estimated: false } : row);
      }
      Object.assign(page, { rows, stamp: now(), estimated: Boolean(estimated), busy: false, expired: false });
      watch(page);
    }
    page.state = state;
    page.error = message || '';
    render(page);
  }

  async function refresh() {
    const page = active;
    if (!page || page.busy) return;
    page.busy = true;
    page.expired = false;
    render(page);
    refreshDeadline = clock.setTimeout(() => stale(page, '刷新超时，请重试'), STALE_AFTER);
    try {
      // 命令确认收到请求后，仍要等下一条带列表的推送。
      await requestRefresh();
    } catch (error) {
      if (active === page && page.busy) closed(page, error);
    }
  }

  async function start(name) {
    stop();
    const page = { name, rows: null, stamp: null, state: 'connecting', busy: true, error: '' };
    active = page;
    watch(page);
    render(page);
    try {
      await subscribe(name, frame => receive(page, frame));
    } catch (error) {
      closed(page, error);
    }
  }
  return { start, stop, refresh };
}

export function selectPosition(rows, previous, delta = 0) {
  const sorted = [...rows].sort((a, b) =>
    a.instId.localeCompare(b.instId) || a.direction.localeCompare(b.direction) || a.key.localeCompare(b.key));
  if (!sorted.length) return { row: null, index: 0 };
  const selected = Math.max(0, sorted.findIndex(row => row.key === previous));
  const index = (selected + delta + sorted.length) % sorted.length;
  return { row: sorted[index], index: index + 1 };
}

export function signed(value, unit = '') {
  if (!value) return '—';
  const plus = /^[\d.]+$/.test(value) && /[1-9]/.test(value);
  return (plus ? '+' : '') + value + unit;
}

export function pnl(row) {
  return row.ccy ? signed(row.upl, ' ' + row.ccy) : '—';
}

export function tone(value) {
  if (!value || !/[1-9]/.test(value)) return '';
  return value.startsWith('-') ? 'down' : 'up';
}

export function accountTarget({ visible, panel, requested, summary, mode, chart }) {
  if (!visible) return '';
  if (panel === 'account') return requested;
  if (panel === 'chart' && chart && mode === 'default') return 'chart';
  return !panel && summary && mode === 'default' ? 'summary' : '';
}
