(() => {
  const { invoke } = window.__TAURI__.core;
  const search = document.querySelector('#market-search');
  const results = document.querySelector('#search-results');
  const list = document.querySelector('#watchlist');
  const empty = document.querySelector('#watchlist-empty');
  const error = document.querySelector('#watchlist-error');
  let searchVersion = 0;
  let searchTimer;
  let saving = false;
  let watchlist = [];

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
    } catch (failure) {
      error.textContent = String(failure);
    } finally {
      saving = false;
    }
  }

  function render(pairs) {
    watchlist = pairs;
    empty.hidden = pairs.length > 0;
    list.replaceChildren(...pairs.map((pair, index) => {
      const row = document.createElement('li');
      const label = document.createElement('strong');
      label.textContent = name(pair);
      const actions = document.createElement('div');
      actions.className = 'row-actions';
      const move = (up) => edit({ type: 'move', symbol: pair.symbol, up });
      const up = button('↑', () => move(true), `上移 ${name(pair)}`);
      const down = button('↓', () => move(false), `下移 ${name(pair)}`);
      up.disabled = index === 0;
      down.disabled = index === pairs.length - 1;
      actions.append(up, down, button('移除', () => edit({ type: 'remove', symbol: pair.symbol }), `移除 ${name(pair)}`));
      row.append(label, actions);
      return row;
    }));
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
})();
