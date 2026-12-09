(() => {
  const { invoke } = window.__TAURI__.core;
  const search = document.querySelector('#market-search');
  const results = document.querySelector('#search-results');
  const list = document.querySelector('#watchlist');
  const empty = document.querySelector('#watchlist-empty');
  const error = document.querySelector('#watchlist-error');
  const removeDialog = document.querySelector('#remove-dialog');
  const removeMessage = document.querySelector('#remove-message');
  const removeError = document.querySelector('#remove-error');
  const confirmRemove = document.querySelector('#confirm-remove');
  let pendingRemoval;
  let searchVersion = 0;
  let searchTimer;
  let saving = false;
  let watchlist = [];
  let quotes = new Map();

  const name = (pair) => `${pair.base}/${pair.quote}`;

  function button(label, action, title = label) {
    const node = document.createElement('button');
    node.type = 'button';
    node.textContent = label;
    node.setAttribute('aria-label', title);
    node.addEventListener('click', action);
    return node;
  }

  async function edit(change) {
    if (saving) return;
    saving = true;
    error.textContent = '';
    try {
      render(await invoke('edit_watchlist', { edit: change }));
      if (change.type === 'add') {
        search.value = '';
        searchVersion += 1;
        results.replaceChildren();
        search.focus();
      }
      return true;
    } catch (failure) {
      error.textContent = String(failure);
    } finally {
      saving = false;
    }
  }

  async function askToRemove(pair) {
    const selection = { pair };
    pendingRemoval = selection;
    removeMessage.textContent = '正在读取提醒配置…';
    removeError.textContent = '';
    confirmRemove.disabled = true;
    removeDialog.showModal();
    try {
      const rules = await invoke('list_rules', { symbol: pair.symbol });
      if (pendingRemoval !== selection) return;
      const count = rules.length;
      removeMessage.textContent = count
        ? `移出 ${name(pair)} 后将暂停它的 ${count} 条提醒。提醒配置和记录会保留。`
        : `${name(pair)} 当前有 0 条提醒，确认移出自选？`;
      confirmRemove.disabled = false;
    } catch (failure) {
      if (pendingRemoval === selection) removeError.textContent = String(failure);
    }
  }

  function render(pairs) {
    watchlist = pairs;
    empty.hidden = pairs.length > 0;
    list.replaceChildren(...pairs.map((pair, index) => {
      const row = document.createElement('li');
      row.dataset.symbol = pair.symbol;
      const label = document.createElement('strong');
      label.textContent = name(pair);
      const actions = document.createElement('div');
      actions.className = 'row-actions';
      const move = (up) => edit({ type: 'move', symbol: pair.symbol, up });
      const up = button('↑', () => move(true), `上移 ${name(pair)}`);
      const down = button('↓', () => move(false), `下移 ${name(pair)}`);
      up.disabled = index === 0;
      down.disabled = index === pairs.length - 1;
      const alerts = button('提醒', () => window.dispatchEvent(new CustomEvent('edit-alerts', { detail: pair })), `${name(pair)} 价格提醒`);
      actions.append(up, down, alerts, button('移除', () => askToRemove(pair), `移除 ${name(pair)}`));
      const numbers = document.createElement('div');
      numbers.className = 'numbers';
      const price = document.createElement('strong');
      price.className = 'quote-price';
      const notice = document.createElement('span');
      notice.className = 'quote-notice';
      numbers.append(price, notice);
      row.append(label, numbers, actions);
      return row;
    }));
    displayQuotes();
  }

  function displayQuotes() {
    for (const row of list.children) {
      const quote = quotes.get(row.dataset.symbol);
      const numbers = row.querySelector('.numbers');
      const notice = row.querySelector('.quote-notice');
      row.querySelector('.quote-price').textContent = quote?.price ?? '—';
      numbers.dataset.stale = String(Boolean(quote?.stale));
      numbers.dataset.waiting = String(!quote?.price);
      notice.dataset.negative = String(Boolean(quote?.negative));
      notice.textContent = quote?.price
        ? [quote.change ?? '—', quote.stale ? '已过期' : ''].filter(Boolean).join(' · ')
        : '等待报价';
    }
  }

  function setQuotes(rows) {
    quotes = new Map(rows.map((row) => [row.symbol, row]));
    displayQuotes();
  }

  search.addEventListener('input', () => {
    const version = ++searchVersion;
    const query = search.value.trim();
    clearTimeout(searchTimer);
    results.replaceChildren();
    if (!query) return;
    searchTimer = setTimeout(async () => {
      try {
        const pairs = await invoke('search_pairs', { query });
        if (version !== searchVersion) return;
        results.replaceChildren(...pairs.map((pair) => {
          const row = document.createElement('li');
          const label = document.createElement('span');
          label.textContent = name(pair);
          const added = watchlist.some((item) => item.symbol === pair.symbol);
          const add = button(added ? '已添加' : '添加', () => edit({ type: 'add', symbol: pair.symbol }), `添加 ${name(pair)}`);
          add.disabled = added;
          row.append(label, add);
          return row;
        }));
        if (!pairs.length) {
          const row = document.createElement('li');
          row.textContent = '没有匹配的现货交易对。';
          results.append(row);
        }
      } catch (failure) {
        if (version === searchVersion) error.textContent = String(failure);
      }
    }, 140);
  });

  invoke('list_watchlist').then(render).catch((failure) => {
    error.textContent = String(failure);
  });
  document.querySelector('#cancel-remove').addEventListener('click', () => removeDialog.close());
  confirmRemove.addEventListener('click', async () => {
    if (!pendingRemoval) return;
    confirmRemove.disabled = true;
    const removed = await edit({ type: 'remove', symbol: pendingRemoval.pair.symbol });
    if (removed) {
      removeDialog.close();
      search.focus();
    } else {
      removeError.textContent = error.textContent;
      confirmRemove.disabled = false;
    }
  });
  removeDialog.addEventListener('close', () => { pendingRemoval = undefined; });
  window.__TAURI__.event.listen('quotes', ({ payload }) => setQuotes(payload))
    .then(() => invoke('quote_snapshot'))
    .then(setQuotes)
    .catch((failure) => { error.textContent = String(failure); });
})();
