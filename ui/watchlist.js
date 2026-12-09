(() => {
  const { invoke } = window.__TAURI__.core;
  const list = document.querySelector('#watchlist');
  const empty = document.querySelector('#watchlist-empty');
  const error = document.querySelector('#watchlist-error');
  const searchDialog = document.querySelector('#search-dialog');
  const search = document.querySelector('#market-search');
  const results = document.querySelector('#search-results');
  const searchStatus = document.querySelector('#search-status');
  const searchError = document.querySelector('#search-error');
  const pairDialog = document.querySelector('#pair-dialog');
  const pairError = document.querySelector('#pair-error');
  const moveUp = document.querySelector('#move-up');
  const moveDown = document.querySelector('#move-down');
  const removeDialog = document.querySelector('#remove-dialog');
  const removeMessage = document.querySelector('#remove-message');
  const removeError = document.querySelector('#remove-error');
  const confirmRemove = document.querySelector('#confirm-remove');
  let searchVersion = 0;
  let searchTimer;
  let matches = [];
  let saving = false;
  let selectedPair;
  let pendingRemoval;
  let watchlist = [];
  let quotes = new Map();

  const name = (pair) => `${pair.base}/${pair.quote}`;

  function showPair(pair) {
    selectedPair = pair;
    const index = watchlist.findIndex((item) => item.symbol === pair.symbol);
    document.querySelector('#pair-heading').textContent = name(pair);
    moveUp.disabled = index === 0;
    moveDown.disabled = index === watchlist.length - 1;
    pairError.textContent = '';
    window.tickViews.open(pairDialog);
  }

  function quoteRow(pair) {
    const item = document.createElement('li');
    item.dataset.symbol = pair.symbol;
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'quote-grid quote-row';
    row.title = `管理 ${name(pair)}`;
    row.setAttribute('aria-haspopup', 'dialog');
    row.addEventListener('click', () => showPair(pair));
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
    const connection = visible[0]?.connection;
    const cached = visible.filter(row => row.price);
    const allStale = cached.length > 0 && cached.every(row => row.stale);
    const state = !watchlist.length ? 'empty' : allStale ? 'stale' : !stamps.length ? 'waiting' : 'live';
    document.querySelector('main').dataset.state = state;
    document.querySelector('#stale-banner').hidden = !allStale;
    document.querySelector('#stale-message').textContent = `行情已过期 · 显示 ${latest} 的最后价格`;
    const label = connection === 'snapshot' ? '快照' : '实时';
    const searchButton = document.querySelector('#open-search');
    searchButton.dataset.state = state;
    document.querySelector('#feed-status').textContent = state === 'empty' ? '未添加币种' : allStale ? '连接中断 · 缓存报价'
      : `${state === 'waiting' ? '连接中' : label} · ${watchlist.length}${compact.matches ? '' : ' 个自选'}`;
    document.querySelector('#feed-time').textContent = stamps.length ? latest : '';
    document.querySelector('#quote-updated').textContent = allStale ? '非实时 · 重新连接后自动刷新，过期行情暂停提醒' : `更新于 ${latest} · Binance 现货`;
    updateScrollHint();
    for (const item of list.children) {
      const quote = quotes.get(item.dataset.symbol);
      const row = item.firstElementChild;
      const waiting = !quote?.price;
      const stale = Boolean(quote?.stale);
      const change = item.querySelector('.quote-notice');
      item.querySelector('.quote-price').textContent = quote?.price ?? '—';
      const age = item.querySelector('.quote-age');
      age.hidden = !waiting && (!stale || allStale);
      age.textContent = waiting ? '等待报价…' : '非实时';
      row.dataset.waiting = String(waiting);
      row.dataset.stale = String(stale);
      change.textContent = waiting ? '待报价' : (quote.change ?? '—').replace('-', '−');
      let tone = 'neutral';
      if (!stale && quote?.change && parseFloat(quote.change) !== 0) {
        tone = quote.negative ? 'down' : 'up';
      }
      change.dataset.tone = tone;
      const base = item.querySelector('.ticker').textContent;
      const summary = waiting ? '等待报价' : `${quote.price} USDT，24 小时涨跌 ${quote.change ?? '暂无'}`;
      row.setAttribute('aria-label', `${base}，${summary}${stale ? '，已过期' : ''}，管理交易对`);
    }
  }

  function render(pairs) {
    watchlist = pairs;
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

  async function moveSelected(up) {
    const { symbol } = selectedPair;
    if (await edit({ type: 'move', symbol, up }, pairError) && pairDialog.open && selectedPair.symbol === symbol) {
      pairDialog.close();
      focusRow(watchlist.findIndex((pair) => pair.symbol === symbol));
    }
  }

  moveUp.addEventListener('click', () => moveSelected(true));
  moveDown.addEventListener('click', () => moveSelected(false));
  document.querySelector('#open-rules').addEventListener('click', () => {
    window.dispatchEvent(new CustomEvent('edit-alerts', { detail: selectedPair }));
  });
  document.querySelector('#remove-pair').addEventListener('click', () => requestRemoval(selectedPair));
  async function requestRemoval(pair) {
    pendingRemoval = pair;
    removeMessage.textContent = '正在读取提醒配置…';
    removeError.textContent = '';
    confirmRemove.disabled = true;
    window.tickViews.open(removeDialog);
    try {
      const rules = await invoke('list_rules', { symbol: pair.symbol });
      if (!removeDialog.open || pendingRemoval !== pair) return;
      removeMessage.textContent = rules.length
        ? `移出 ${name(pair)} 后将暂停它的 ${rules.length} 条提醒。提醒配置和记录会保留。`
        : `${name(pair)} 当前有 0 条提醒，确认移出自选？`;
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
      if (pairDialog.open && selectedPair === pair) pairDialog.close();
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
      handle.setAttribute('aria-label', `调整 ${pair.base} 顺序，方向键上下移动`);
      const number = document.createElement('small');
      number.textContent = index + 1;
      const label = document.createElement('strong');
      label.textContent = pair.base + ' / ' + pair.quote;
      li.append(handle, number, label);
      if (!index) {
        const tag = document.createElement('span'); tag.className = 'first-tag'; tag.textContent = '任务栏'; li.append(tag);
      }
      const remove = document.createElement('button');
      remove.className = 'remove-item'; remove.textContent = '×'; remove.setAttribute('aria-label', '移出 ' + pair.base);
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
  async function reorder(symbol, index) {
    const symbols = watchlist.map(pair => pair.symbol);
    symbols.splice(symbols.indexOf(symbol), 1); symbols.splice(index, 0, symbol);
    if (await edit({ type: 'reorder', symbols }, searchError)) {
      managed.children[index]?.querySelector('.sort-handle').focus();
    }
  }

  function resetSearch() {
    clearTimeout(searchTimer);
    searchVersion += 1;
    searchStatus.textContent = '';
    searchError.textContent = '';
    matches = [];
    results.replaceChildren();
  }
  function openSearch() {
    resetSearch();
    search.value = '';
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
    const label = document.createElement('span');
    label.textContent = pair.base + ' / ' + pair.quote;
    const full = document.createElement('small');
    full.textContent = assetNames[pair.base] || '';
    const add = document.createElement('button');
    add.type = 'button';
    add.disabled = watchlist.some((current) => current.symbol === pair.symbol);
    add.textContent = add.disabled ? '已添加' : '添加';
    add.setAttribute('aria-label', `${add.textContent} ${name(pair)}`);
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
  search.addEventListener('input', () => {
    resetSearch();
    const version = searchVersion;
    const query = search.value.trim();
    if (!query) return;
    searchStatus.textContent = '正在搜索…';
    searchTimer = setTimeout(async () => {
      try {
        const pairs = await invoke('search_pairs', { query });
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
  }
  window.__TAURI__.event.listen('quotes', ({ payload }) => setQuotes(payload))
    .then(() => invoke('quote_snapshot'))
    .then(setQuotes)
    .catch((failure) => { error.textContent = String(failure); });
})();
