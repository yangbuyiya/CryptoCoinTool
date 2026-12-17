import { exchangeName, feedStatus, pairLabel, quoteNote, showSources } from './exchange.mjs';

(() => {
  const { invoke } = window.__TAURI__.core;
  const list = document.querySelector('#watchlist');
  const empty = document.querySelector('#watchlist-empty');
  const error = document.querySelector('#watchlist-error');
  const searchDialog = document.querySelector('#search-dialog');
  const search = document.querySelector('#market-search');
  const exchangePicker = document.querySelector('#market-exchange');
  const results = document.querySelector('#search-results');
  const searchStatus = document.querySelector('#search-status');
  const searchError = document.querySelector('#search-error');
  const removeDialog = document.querySelector('#remove-dialog');
  const removeMessage = document.querySelector('#remove-message');
  const removeError = document.querySelector('#remove-error');
  const confirmRemove = document.querySelector('#confirm-remove');
  let searchVersion = 0;
  let searchTimer;
  let matches = [];
  let saving = false;
  let pendingRemoval;
  let watchlist = [];
  let withSources = false;
  let sourceText = '';
  let quotes = new Map();

  const name = (pair) => `${pair.base}/${pair.quote}`;

  function quoteRow(pair) {
    const item = document.createElement('li');
    item.dataset.symbol = pair.symbol;
    item.dataset.source = exchangeName(pair);
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'quote-grid quote-row';
    row.title = `设置 ${pairLabel(pair)} 到价提醒`;
    row.setAttribute('aria-haspopup', 'dialog');
    row.addEventListener('click', () => window.dispatchEvent(new CustomEvent('edit-alerts', { detail: pair })));
    const symbol = document.createElement('span');
    symbol.className = 'symbol-cell';
    const ticker = document.createElement('strong');
    ticker.className = 'ticker';
    ticker.textContent = pair.base;
    const age = document.createElement('span');
    age.className = 'quote-age';
    age.textContent = '已过期';
    symbol.append(ticker, age);
    const price = document.createElement('strong');
    price.className = 'quote-price';
    const change = document.createElement('span');
    change.className = 'quote-notice';
    row.append(symbol, price, change);
    item.append(row);
    return item;
  }

  const timeFormat = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false });
  const compact = matchMedia('(max-width: 289px), (max-height: 151px)');
  const scroll = document.querySelector('#quote-scroll');

  function updateScrollHint() {
    const remaining = Math.max(0, scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight);
    const height = list.firstElementChild?.getBoundingClientRect().height || 41;
    const count = Math.ceil((remaining - 1) / height);
    document.querySelector('#scroll-hint').textContent = count > 0 ? `↓ 另有 ${count} 项 · 可滚动` : '';
  }
  function displayQuotes() {
    const visible = watchlist.map(pair => quotes.get(pair.symbol)).filter(Boolean);
    const stamps = visible.map(row => row.timeMs).filter(Number.isFinite);
    const latest = stamps.length ? timeFormat.format(Math.max(...stamps)) : '—';
    const { label, anyOffline, allOffline } = feedStatus(visible);
    const cached = visible.filter(row => row.price);
    const allStale = cached.length > 0 && cached.every(row => row.stale);
    const state = !watchlist.length ? 'empty' : allStale ? 'stale' : !stamps.length ? 'waiting' : 'live';
    document.querySelector('main').dataset.state = state;
    document.querySelector('#stale-banner').hidden = !allStale && !(allOffline && state === 'waiting');
    document.querySelector('#stale-message').textContent = allStale ? `行情已过期 · 显示 ${latest} 的最后价格` : '连接中断 · 等待首次报价';
    const searchButton = document.querySelector('#open-search');
    searchButton.dataset.state = state === 'live' && anyOffline ? 'reconnecting' : state;
    document.querySelector('#feed-status').textContent = state === 'empty' ? '未添加币种' : allStale ? '连接中断 · 缓存报价'
      : `${state === 'waiting' && !anyOffline ? '连接中' : label} · ${watchlist.length}${compact.matches ? '' : ' 个自选'}`;
    document.querySelector('#feed-time').textContent = stamps.length ? latest : '';
    document.querySelector('#quote-updated').textContent = allStale ? '非实时 · 重新连接后自动刷新，过期行情暂停提醒' : `更新于 ${latest} · ${sourceText} 现货`;
    updateScrollHint();
    for (const item of list.children) {
      const quote = quotes.get(item.dataset.symbol);
      const row = item.firstElementChild;
      const waiting = !quote?.price;
      const stale = Boolean(quote?.stale);
      const change = item.querySelector('.quote-notice');
      item.querySelector('.quote-price').textContent = quote?.price ?? '—';
      const age = item.querySelector('.quote-age');
      const source = item.dataset.source;
      age.textContent = quoteNote(quote, withSources ? source : '');
      age.hidden = !age.textContent || (allStale && !withSources);
      row.dataset.offline = String(quote?.connection === 'offline');
      row.dataset.waiting = String(waiting);
      row.dataset.stale = String(stale);
      change.textContent = waiting ? '待报价' : (quote.change ?? '—').replace('-', '−');
      let tone = 'neutral';
      if (!stale && quote?.change && parseFloat(quote.change) !== 0) {
        tone = quote.negative ? 'down' : 'up';
      }
      change.dataset.tone = tone;
      const base = item.querySelector('.ticker').textContent;
      const showChange = document.body.dataset.showChange !== 'false';
      const summary = waiting ? '等待报价' : `${quote.price} USDT${showChange ? `，24 小时涨跌 ${quote.change ?? '暂无'}` : ''}`;
      row.setAttribute('aria-label', `${base}，${source}，${summary}${stale ? '，已过期' : ''}，设置到价提醒`);
    }
  }

  function render(pairs) {
    watchlist = pairs;
    withSources = showSources(pairs);
    sourceText = [...new Set(pairs.map(exchangeName))].join(' / ');
    empty.hidden = pairs.length > 0;
    for (const el of [scroll, document.querySelector('#quote-head'), document.querySelector('#quote-footer')]) el.hidden = !pairs.length;
    list.replaceChildren(...pairs.map(quoteRow));
    displayQuotes();
    renderManaged();
    if (matches.length) results.replaceChildren(...matches.map(searchResult));
  }

  async function edit(change, errorOutput) {
    if (saving) return false;
    saving = true;
    errorOutput.textContent = '';
    try {
      render(await invoke('edit_watchlist', { edit: change }));
      return true;
    } catch (failure) {
      errorOutput.textContent = String(failure);
      return false;
    } finally {
      saving = false;
    }
  }

  function focusRow(index) {
    const row = list.children[Math.min(index, list.children.length - 1)];
    (row?.firstElementChild ?? document.querySelector('#add-first')).focus();
  }

  const tierNames = { buy: '买入价', takeProfit: '止盈价', stopLoss: '止损价' };
  async function requestRemoval(pair) {
    pendingRemoval = pair;
    removeMessage.textContent = '正在读取提醒配置…';
    removeError.textContent = '';
    document.querySelector('#remove-details').textContent = '';
    document.querySelector('#remove-records').replaceChildren();
    confirmRemove.disabled = true;
    window.tickViews.open(removeDialog);
    try {
      const [rules, history] = await Promise.all([invoke('list_rules', { symbol: pair.symbol }), invoke('alert_history')]);
      if (!removeDialog.open || pendingRemoval !== pair) return;
      const records = history.filter(record => record.pair.symbol === pair.symbol);
      document.querySelector('#remove-heading').textContent = '触发记录 · ' + records.length + ' 条';
      window.tickRecords(document.querySelector('#remove-records'), records.slice(0,3));
      removeMessage.textContent = `移出 ${pairLabel(pair)} 将暂停 ${rules.length} 条提醒`;
      const counts = { buy: 0, takeProfit: 0, stopLoss: 0 };
      for (const rule of rules) counts[rule.kind] += 1;
      const parts = Object.entries(counts).filter(([, n]) => n > 0).map(([kind, n]) => `${n} 条${tierNames[kind]}`);
      document.querySelector('#remove-details').textContent = parts.length
        ? `移出将暂停 ${parts.join(' + ')}，共 ${rules.length} 档。规则与触发记录都会保留，重新添加 ${pair.base} 后由你手动启用。`
        : `${pair.base} 没有关联提醒档位，移出不会影响提醒记录。`;
      confirmRemove.disabled = false;
    } catch (failure) {
      if (pendingRemoval === pair) removeError.textContent = String(failure);
    }
  }
  confirmRemove.addEventListener('click', async () => {
    const pair = pendingRemoval;
    if (!pair) return;
    const index = watchlist.findIndex((item) => item.symbol === pair.symbol);
    confirmRemove.disabled = true;
    if (await edit({ type: 'remove', symbol: pair.symbol }, removeError)) {
      if (removeDialog.open && pendingRemoval === pair) removeDialog.close();
      if (!document.querySelector('dialog[open]')) focusRow(index);
    } else {
      confirmRemove.disabled = false;
    }
  });
  removeDialog.addEventListener('close', () => { if (!removeDialog.open) pendingRemoval = undefined; });

  const managed = document.querySelector('#managed-pairs');
  const assetNames = { BTC: 'Bitcoin', ETH: 'Ethereum', SOL: 'Solana', SHIB: 'Shiba Inu', DOGE: 'Dogecoin' };
  let drag;
  function renderManaged() {
    document.querySelector('#manage-count').textContent = `我的自选 · ${watchlist.length}（拖动排序）`;
    managed.replaceChildren(...watchlist.map((pair, index) => {
      const li = document.createElement('li');
      li.dataset.symbol = pair.symbol;
      const handle = document.createElement('button');
      handle.className = 'sort-handle';
      handle.type = 'button';
      handle.textContent = '⠿';
      const name = withSources ? pairLabel(pair) : pair.base;
      handle.setAttribute('aria-label', `调整 ${name} 顺序，方向键上下移动`);
      const number = document.createElement('small');
      number.textContent = index + 1;
      const label = document.createElement('strong');
      label.textContent = pairLabel(pair);
      li.append(handle, number, label);
      if (!index) {
        const tag = document.createElement('span'); tag.className = 'first-tag'; tag.textContent = '任务栏'; li.append(tag);
      }
      const remove = document.createElement('button');
      remove.className = 'remove-item'; remove.textContent = '×'; remove.setAttribute('aria-label', '移出 ' + name);
      remove.addEventListener('click', () => requestRemoval(pair));
      li.append(remove);
      handle.addEventListener('keydown', event => {
        const next = index + (event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0);
        if (next !== index && next >= 0 && next < watchlist.length) {
          event.preventDefault(); reorder(pair.symbol, next);
        }
      });
      handle.addEventListener('pointerdown', event => {
        if (event.button !== 0 || saving) return;
        drag = { symbol: pair.symbol, pointer: event.pointerId, row: li };
        li.classList.add('dragging');
        handle.setPointerCapture(event.pointerId);
      });
      return li;
    }));
  }
  function endDrag() {
    drag?.row.classList.remove('dragging');
    managed.querySelector('.drop-target')?.classList.remove('drop-target');
    drag = undefined;
  }
  document.addEventListener('pointermove', event => {
    if (!drag || drag.pointer !== event.pointerId) return;
    const over = document.elementFromPoint(event.clientX, event.clientY)?.closest('#managed-pairs li');
    managed.querySelector('.drop-target')?.classList.remove('drop-target');
    if (over && over !== drag.row) over.classList.add('drop-target');
    over?.scrollIntoView({ block: 'nearest' });
  });
  document.addEventListener('pointerup', event => {
    if (!drag || drag.pointer !== event.pointerId) return;
    const over = document.elementFromPoint(event.clientX, event.clientY)?.closest('#managed-pairs li');
    if (over && over !== drag.row) reorder(drag.symbol, [...managed.children].indexOf(over));
    endDrag();
  });
  document.addEventListener('pointercancel', endDrag);
  window.addEventListener('blur', endDrag);
  async function submitReorder(symbol, index, hooks = {}) {
    const symbols = watchlist.map(pair => pair.symbol);
    symbols.splice(symbols.indexOf(symbol), 1); symbols.splice(index, 0, symbol);
    const saved = await edit({ type: 'reorder', symbols }, hooks.errorOutput ?? searchError);
    if (saved) hooks.onCommitted?.(index);
    else hooks.onFailed?.();
    return saved;
  }
  function reorder(symbol, index) {
    return submitReorder(symbol, index, { onCommitted: (at) => managed.children[at]?.querySelector('.sort-handle').focus() });
  }

  // —— 首页长按拖动排序 ——
  const LONG_PRESS_MS = 400;
  const DRAG_THRESHOLD_PX = 6;
  const EDGE_SCROLL_PX = 24;
  let homeDrag;
  let edgeFrame = 0;

  function cancelHomePress() {
    clearTimeout(homeDrag?.timer);
    homeDrag = undefined;
  }
  function stopHomeEdgeScroll() {
    cancelAnimationFrame(edgeFrame);
    edgeFrame = 0;
  }
  function beginHomeDrag() {
    const row = homeDrag?.row;
    if (!row || !row.isConnected) { cancelHomePress(); return; }
    homeDrag.active = true;
    row.classList.add('dragging');
    row.setPointerCapture(homeDrag.pointer);
    // 吞掉拖动结束后浏览器补发的 click，避免误开到价提醒
    row.addEventListener('click', (event) => { event.stopPropagation(); event.preventDefault(); }, { capture: true, once: true });
    edgeFrame = requestAnimationFrame(scrollHomeEdge);
  }
  function finishHomeDrag() {
    stopHomeEdgeScroll();
    const { row, symbol } = homeDrag;
    const index = [...list.children].indexOf(row);
    const moved = index !== watchlist.findIndex((pair) => pair.symbol === symbol);
    homeDrag = undefined;
    row.classList.remove('dragging');
    if (moved) submitReorder(symbol, index, { errorOutput: error, onFailed: () => render(watchlist) });
  }
  function abortHomeDrag() {
    if (!homeDrag) return;
    stopHomeEdgeScroll();
    if (homeDrag.active) {
      homeDrag.row.classList.remove('dragging');
      render(watchlist);
    }
    cancelHomePress();
  }
  function scrollHomeEdge() {
    if (!homeDrag?.active) { edgeFrame = 0; return; }
    const rect = scroll.getBoundingClientRect();
    const y = homeDrag.lastY;
    let delta = 0;
    if (y < rect.top + EDGE_SCROLL_PX) delta = -Math.ceil((rect.top + EDGE_SCROLL_PX - y) / 3);
    else if (y > rect.bottom - EDGE_SCROLL_PX) delta = Math.ceil((y - (rect.bottom - EDGE_SCROLL_PX)) / 3);
    if (delta) {
      scroll.scrollTop += delta;
      previewHomeReorder();
    }
    edgeFrame = requestAnimationFrame(scrollHomeEdge);
  }
  function previewHomeReorder() {
    const row = homeDrag.row;
    const target = [...list.children].find((sibling) => sibling !== row &&
      homeDrag.lastY < sibling.getBoundingClientRect().top + sibling.getBoundingClientRect().height / 2);
    if (target) {
      if (target.previousElementSibling !== row) list.insertBefore(row, target);
    } else if (list.lastElementChild !== row) {
      list.append(row);
    }
  }
  list.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || saving || drag || homeDrag) return;
    const li = event.target.closest('#watchlist li');
    if (!li) return;
    homeDrag = {
      symbol: li.dataset.symbol, row: li, pointer: event.pointerId,
      startX: event.clientX, startY: event.clientY, lastY: event.clientY, timer: 0,
    };
    homeDrag.timer = setTimeout(beginHomeDrag, LONG_PRESS_MS);
  });
  document.addEventListener('pointermove', (event) => {
    if (!homeDrag || homeDrag.pointer !== event.pointerId) return;
    if (!homeDrag.row.isConnected) { abortHomeDrag(); return; }
    homeDrag.lastY = event.clientY;
    if (!homeDrag.active) {
      if (Math.hypot(event.clientX - homeDrag.startX, event.clientY - homeDrag.startY) > DRAG_THRESHOLD_PX) cancelHomePress();
      return;
    }
    previewHomeReorder();
  });
  document.addEventListener('pointerup', (event) => {
    if (!homeDrag || homeDrag.pointer !== event.pointerId) return;
    if (!homeDrag.active) { cancelHomePress(); return; }
    finishHomeDrag();
  });
  document.addEventListener('pointercancel', () => { if (homeDrag) abortHomeDrag(); });
  window.addEventListener('blur', () => { if (homeDrag) abortHomeDrag(); });

  function resetSearch() {
    clearTimeout(searchTimer);
    searchVersion += 1;
    searchStatus.textContent = '';
    searchError.textContent = '';
    matches = [];
    results.replaceChildren();
  }
  async function openSearch() {
    await window.tickWindowSettingsSaved();
    resetSearch();
    search.value = '';
    exchangePicker.value = document.querySelector('#market-source').value;
    window.tickViews.open(searchDialog);
    search.focus();
  }
  document.querySelector('#open-search').addEventListener('click', openSearch);
  document.querySelector('#add-first').addEventListener('click', openSearch);
  searchDialog.addEventListener('close', () => {
    if (searchDialog.open) return;
    resetSearch();
    if (document.activeElement === document.body && list.children.length) focusRow(0);
  });

  function searchResult(pair) {
    const item = document.createElement('li');
    item.dataset.symbol = pair.symbol;
    const label = document.createElement('span');
    label.textContent = pairLabel(pair);
    const full = document.createElement('small');
    full.textContent = assetNames[pair.base] || '';
    const add = document.createElement('button');
    add.type = 'button';
    add.disabled = watchlist.some((current) => current.symbol === pair.symbol);
    add.textContent = add.disabled ? '已添加' : '添加';
    add.setAttribute('aria-label', `${add.textContent} ${name(pair)}`);
    add.setAttribute('aria-description', exchangeName(pair));
    add.addEventListener('click', async () => {
      const version = searchVersion;
      if (await edit({ type: 'add', symbol: pair.symbol }, searchError) && searchDialog.open && version === searchVersion) {
        search.focus();
        search.select();
      }
    });
    item.append(label, full, add);
    return item;
  }
  function searchPairs() {
    resetSearch();
    const version = searchVersion;
    const query = search.value.trim();
    const exchange = exchangePicker.value;
    if (!query) return;
    searchStatus.textContent = '正在搜索…';
    searchTimer = setTimeout(async () => {
      try {
        const pairs = await invoke('search_pairs', { query, exchange });
        if (version !== searchVersion) return;
        matches = pairs;
        searchStatus.textContent = pairs.length ? `搜索结果 · ${pairs.length}` : '没有匹配的现货交易对。';
        results.replaceChildren(...matches.map(searchResult));
      } catch (failure) {
        if (version !== searchVersion) return;
        searchStatus.textContent = '';
        searchError.textContent = String(failure);
      }
    }, 140);
  }
  search.addEventListener('input', searchPairs);
  exchangePicker.addEventListener('change', () => {
    searchPairs();
    search.focus();
  });

  document.querySelector('#retry-quotes').addEventListener('click', async event => {
    const button = event.currentTarget;
    button.disabled = true;
    try { await invoke('retry_quotes'); }
    catch (failure) { error.textContent = String(failure); }
    finally { setTimeout(() => { button.disabled = false; }, 1000); }
  });
  document.addEventListener('keydown', event => {
    if (event.key === '/' && !event.ctrlKey && !event.altKey && !event.metaKey &&
        !document.querySelector('dialog[open]') && !event.target.closest('input, textarea, [contenteditable="true"]')) {
      event.preventDefault();
      openSearch();
    }
  });
  window.addEventListener('resize', displayQuotes);
  scroll.addEventListener('scroll', updateScrollHint, { passive: true });
  document.querySelector('#open-alerts').addEventListener('click', () => {
    if (watchlist.length) window.dispatchEvent(new CustomEvent('edit-alerts', { detail: watchlist[0] }));
    else document.querySelector('#open-history').click();
  });
  invoke('list_watchlist').then(render).catch((failure) => { error.textContent = String(failure); });
  function setQuotes(rows) {
    quotes = new Map(rows.map((row) => [row.symbol, row]));
    displayQuotes();
    window.dispatchEvent(new CustomEvent("tick-quotes", { detail: rows }));
  }
  window.__TAURI__.event.listen('quotes', ({ payload }) => setQuotes(payload))
    .then(() => invoke('quote_snapshot'))
    .then(setQuotes)
    .catch((failure) => { error.textContent = String(failure); });
})();
