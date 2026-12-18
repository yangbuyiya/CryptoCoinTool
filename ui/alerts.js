import { exchangeName, pairLabel, showSources } from './exchange.mjs';
import { alertCondition, labels, ruleLabel, signOf, sourceLabel } from './alert-conditions.mjs';
import { pricePoller } from './alert-prices.mjs';

(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = selector => document.querySelector(selector);
  const dialog = $('#rule-dialog'), editor = $('#editor-dialog'), form = $('#rule-form');
  const target = $('#rule-target'), warning = $('#rule-preview'), error = $('#rule-error');
  const list = $('#rules'), select = $('#rule-pair');
  const statuses = { enabled: '监测中', paused: '已暂停', triggered: '已触发' };
  const format = value => String(value).replace(/^(\d+)(.*)$/, (_, whole, fraction) => whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + fraction);
  const when = ms => new Date(ms).toLocaleString('sv-SE', { hour12: false }).slice(5,16);
  function originText(origin, owner){
    if(!origin)return '';
    const stamp=new Date(origin.closedAtMs).toISOString().slice(0,16).replace('T',' ');
    return origin.interval+' '+exchangeName(owner)+' 现货方案 · 收盘 '+stamp+' UTC';
  }
  let pair, editing, condition, confirmation, enabling, busy = false, revision = 0;
  let withSources = false;

  let tab = 'rules', trendPage, chartPage;
  const wantsChart = () => tab === 'chart' && dialog.open && dialog.hasAttribute('data-active');
  async function syncChart() {
    if (!wantsChart()) { chartPage?.hide(); return; }
    const selected=pair;
    try {
      chartPage=await import('./chart-page.mjs');
      if (wantsChart() && pair===selected) await chartPage.open(selected);
    } catch (failure) { if (wantsChart()) $('#chart-content').textContent=String(failure); }
  }
  const wantsTrend = () => tab === 'trend' && dialog.open && dialog.hasAttribute('data-active');
  async function syncTrend() {
    if (!wantsTrend()) { trendPage?.hide(); return; }
    const selected = pair;
    try {
      trendPage = await import('./trend-page.mjs');
      if (wantsTrend() && pair === selected) trendPage.open(selected);
    } catch (failure) { if (wantsTrend()) $('#trend-content').textContent = String(failure); }
  }
  function selectTab(next) {
    tab = next;
    const trend = tab === 'trend';
    const panel = $('#trend-content');
    if (trend && panel.dataset.symbol !== pair.symbol) {
      panel.dataset.symbol = pair.symbol;
      panel.textContent = '正在读取已收盘 K 线…';
    }
    $('#rule-heading').textContent = pairLabel(pair, withSources);
    for (const name of ['rules','trend','chart']) {
      $('#' + name + '-content').hidden = tab !== name;
      $('#' + name + '-tab').setAttribute('aria-pressed', String(tab === name));
    }
    $('.price-strip').hidden = tab !== 'rules';
    $('#chart-minimize').hidden = tab !== 'chart';
    $('#chart-focus').hidden = tab !== 'chart';
    $('#chart-pair').hidden = tab !== 'chart';
    window.tickViews.setPanel(dialog, tab === 'chart' ? 'chart' : 'rules');
    syncTrend();
    syncPrices();
  }
  $('#rules-tab').onclick = () => selectTab('rules');
  $('#trend-tab').onclick = () => selectTab('trend');
  $('#chart-tab').onclick = () => selectTab('chart');
  $('#chart-minimize').onclick = () => invoke('control_window',{action:'minimize'});
  window.addEventListener('tick-panel-change', syncTrend);
  window.addEventListener('tick-panel-change', syncChart);

  function button(label, fn) {
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'text-button'; b.textContent = label; b.addEventListener('click', fn);
    return b;
  }
  function showQuote(rows) {
    const quote = rows.find(r => r.symbol === pair?.symbol);
    $('#rule-price').textContent = quote?.price ?? '—';
    const change = $('#rule-change');
    change.textContent = quote?.change?.replace('-', '−') ?? '待报价';
    change.dataset.tone = !quote?.change || quote.stale || parseFloat(quote.change) === 0 ? 'neutral' : quote.negative ? 'down' : 'up';
    $('#rule-fresh').textContent = quote?.stale ? '现货报价已过期，现货提醒暂停触发' : '按各档指定的价格判断，报价过期时暂停触发';
  }
  const listPrices = pricePoller(params => invoke('alert_prices', params), prices => {
    for (const el of list.querySelectorAll('.rule-price')) {
      const price = prices?.[el.dataset.source];
      el.closest('.tier').querySelector('.tier-status').textContent = price ? statuses.enabled : '等待报价';
      el.textContent = price ? price + ' USDT' : '等待有效报价';
      el.toggleAttribute('data-waiting', !price);
    }
  }, 1500);
  function syncListPrices() {
    if (!document.hidden && tab === 'rules' && dialog.hasAttribute('data-active') && list.querySelector('.rule-price')) {
      listPrices.start({symbol: pair.symbol});
    } else listPrices.stop();
  }
  function syncPrices() {
    syncListPrices();
    if (!document.hidden && editor.hasAttribute('data-active') && !busy && !confirmation && !enabling) {
      warning.hidden = true;
      $('#editor-price').textContent = '读取中…';
      preview.start(previewParams());
    } else preview.stop();
  }
  window.addEventListener('tick-panel-change', syncPrices);
  document.addEventListener('visibilitychange', syncPrices);
  let rulesRevision = 0;
  async function refreshRules() {
    if (!pair) return;
    const current = ++rulesRevision;
    const symbol = pair.symbol;
    const [rules, records] = await Promise.all([invoke('list_rules', {symbol}), invoke('alert_history')]);
    if (symbol !== pair?.symbol || current !== rulesRevision) return;
    window.dispatchEvent(new Event('chart-rules-changed'));
    $('#rule-empty').hidden = rules.length > 0;
    list.replaceChildren();
    for (const ruleKind of Object.keys(labels)) {
      const group = rules.filter(r => r.kind === ruleKind);
      if (!group.length) continue;
      const h = document.createElement('h3'); h.textContent = labels[ruleKind] + ' · ' + group.length + ' 档'; list.append(h);
      for (const rule of group) {
        const row = document.createElement('article'); row.className = 'tier'; row.dataset.status = rule.status; row.dataset.id = rule.id;
        row.dataset.source = rule.source ?? 'spot';
        const title = document.createElement('span'); title.textContent = ruleLabel(rule);
        const value = document.createElement('strong'); value.textContent = signOf[rule.comparison] + ' ' + format(rule.target) + ' USDT';
        const tag = document.createElement('span'); tag.className = 'tier-status'; tag.textContent = statuses[rule.status];
        const actions = document.createElement('div'); actions.className = 'tier-actions';
        actions.append(button('编辑', () => openEditor(rule)));
        actions.append(button(rule.status === 'enabled' ? '暂停' : '启用', () => commit({type:'setEnabled',id:rule.id,enabled:rule.status !== 'enabled'},rule)));
        actions.append(button('删除', () => commit({type:'delete',id:rule.id})));
        row.append(title,tag,value,actions);
        const basis = document.createElement('small'); basis.className = 'rule-source';
        basis.textContent = sourceLabel(rule.pair, row.dataset.source);
        if (row.dataset.source !== 'spot' && rule.status === 'enabled') {
          tag.textContent = '等待报价';
          const price = document.createElement('span');
          price.className = 'rule-price'; price.dataset.source = row.dataset.source;
          price.textContent = '等待有效报价'; basis.append(price);
        }
        row.append(basis);
        if(rule.origin){
          const source=document.createElement('small');
          source.className='rule-origin';source.textContent=originText(rule.origin, rule.pair);row.append(source);
        }
        const match = rule.status === 'triggered' && records.find(record => record.ruleId === rule.id);
        if (match) {
          const changed = (match.source ?? 'spot') !== row.dataset.source || ruleLabel(match) !== ruleLabel(rule)
            || match.target !== rule.target;
          const previous = changed ? sourceLabel(match.pair, match.source) + ' ' + ruleLabel(match)
            + ' ' + signOf[match.comparison] + ' ' + format(match.target) + ' · ' : '';
          const note = document.createElement('small');
          note.textContent = previous + '触发价 ' + format(match.price) + ' · ' + when(match.timeMs);
          row.append(note);
        }
        list.append(row);
      }
    }
    syncListPrices();
  }
  function previewParams() {
    return { symbol: pair.symbol, ...condition, target: cleanTarget() };
  }
  function setGroup(id, key, value, locked = false) {
    for (const button of $(id).querySelectorAll('button')) {
      button.setAttribute('aria-pressed', String(button.dataset[key] === value));
      button.disabled = busy || enabling || locked;
    }
  }
  function updateEditor() {
    const rule = condition, buy = rule.kind === 'buy', spot = rule.source === 'spot';
    setGroup('#rule-kind', 'kind', rule.kind, Boolean(rule.origin));
    setGroup('#rule-market', 'market', spot ? 'spot' : 'perpetual', buy);
    setGroup('#rule-side', 'side', rule.side, Boolean(rule.origin));
    setGroup('#rule-basis', 'source', rule.source);
    $('#buy-hint').hidden = !buy;
    $('#rule-side').parentElement.hidden = buy;
    $('#rule-basis').parentElement.hidden = spot;
    $('#editor-heading').textContent = (enabling ? '启用' : editing ? '编辑' : '新增') + ruleLabel(rule) + '档位';
    $('#editor-pair').textContent = pairLabel(pair, false);
    $('#editor-direction').textContent = '触发方向 ' + signOf[rule.comparison];
    $('#editor-origin').textContent = originText(rule.origin, pair);
    $('#editor-source').textContent = sourceLabel(pair, rule.source);
    target.readOnly = busy || enabling;
    $('#submit-rule').disabled = busy;
    $('#cancel-rule').disabled = busy;
    editor.querySelector('[data-close]').disabled = busy;
    $('#cancel-rule').textContent = confirmation && !enabling ? '返回修改' : '取消';
    $('#submit-rule').textContent = busy ? '处理中…' : confirmation ? '仍然保存并触发' : enabling ? '重新启用' : '保存档位';
    $('#submit-rule').classList.toggle('warn-action', Boolean(confirmation));
  }
  function openEditor(rule, enable = false, draft) {
    editing = rule; enabling = enable; confirmation = undefined; revision++;
    condition = alertCondition(draft ?? rule);
    $('#editor-error').textContent = ''; warning.hidden = true;
    $('#editor-price').textContent = '读取中…';
    target.value = draft?.target ?? (rule ? format(rule.target) : '');
    updateEditor();
    window.tickViews.open(editor);
    if (!enable) target.focus();
  }
  window.addEventListener('trend-set-alert', ({ detail }) => {
    if (pair && detail.symbol === pair.symbol) openEditor(undefined, false, detail);
  });
  window.addEventListener('chart-edit-alert',async ({detail})=>{
    if(!wantsChart() || pair.symbol!==detail.symbol)return;
    const rules=await invoke('list_rules',{symbol:detail.symbol});
    const rule=rules.find(r=>r.id===detail.id && r.status==='enabled' && (r.source ?? 'spot') === 'spot');
    if(rule && wantsChart() && pair.symbol===detail.symbol)openEditor(rule);
    else await refreshRules();
  });
  function cleanTarget() {
    const value = target.value.trim();
    return /^\d{1,3}(,\d{3})+(\.\d+)?$/.test(value) ? value.replaceAll(',', '') : value;
  }
  function showPrice(price) {
    $('#editor-price').textContent = price ? format(price) + ' USDT' : '暂无有效报价';
  }
  function explain(price) {
    const rule = condition;
    showPrice(price);
    warning.hidden = false;
    warning.querySelector('strong').textContent = ruleLabel(rule) + '已满足触发条件';
    warning.querySelector('p').textContent = sourceLabel(pair, rule.source) + ' ' + format(price)
      + ' ' + signOf[rule.comparison] + ' ' + format(cleanTarget()) + ' USDT。'
      + (enabling ? '启用' : '保存') + '后会立即触发一次并写入记录。';
  }
  const preview = pricePoller(params => invoke('preview_rule', params), result => {
    if (result?.price && result.met && (!editing || editing.status === 'enabled')) explain(result.price);
    else {
      showPrice(result?.price);
      warning.hidden = true;
    }
  }, 4000);
  function changeCondition(delay = 0) {
    confirmation = undefined;
    warning.hidden = true;
    $('#editor-error').textContent = '';
    if (!delay) $('#editor-price').textContent = '读取中…';
    updateEditor();
    preview.start(previewParams(), delay);
  }
  async function commit(edit, rule) {
    if (busy) return;
    busy = true;
    const fromEditor = editor.open, selected = pair, current = revision;
    const stillHere = () => pair === selected && dialog.open && current === revision && editor.open === fromEditor;
    const out = fromEditor ? $('#editor-error') : error; out.textContent = '';
    if (fromEditor) { preview.stop(); updateEditor(); }
    try {
      const result = await invoke('edit_rule', {edit, confirmation: fromEditor ? confirmation : null});
      if (result.status === 'confirm') {
        if (!stillHere()) return;
        if (!fromEditor) openEditor(rule, true);
        confirmation = result.token;
        explain(result.price);
        return;
      }
      if (fromEditor && stillHere()) editor.close();
      await refreshRules();
    } catch (failure) {
      if (stillHere()) {
        out.textContent = String(failure);
        if (fromEditor) {
          confirmation = undefined;
          warning.hidden = true;
          showPrice(null);
        }
      }
    } finally {
      busy = false;
      if (editor.open) { updateEditor(); syncPrices(); }
    }
  }
  async function showPair(selected, next='rules') {
    if (selected.symbol !== pair?.symbol) {
      list.replaceChildren();
      $('#rule-empty').hidden = true;
      showQuote([]);
    }
    pair = selected; error.textContent = '';
    $('#rule-source').textContent = sourceLabel(pair);
    withSources = showSources([pair]);
    selectTab(next);
    if (next==='chart') syncChart();
    window.tickViews.open(dialog);
    const [pairs, rows] = await Promise.all([invoke('list_watchlist'),invoke('quote_snapshot')]);
    if (pair !== selected) return;
    withSources = showSources(pairs);
    $('#rule-heading').textContent = pairLabel(pair, withSources);
    for (const picker of [select, $('#chart-pair')]) {
      picker.replaceChildren(...pairs.map(p => new Option(pairLabel(p, withSources), p.symbol)));
    }
    $('#chart-pair').value = pair.symbol;
    select.value = pair.symbol; showQuote(rows); await refreshRules();
  }
  window.addEventListener('edit-alerts', event => showPair(event.detail).catch(f => { error.textContent = String(f); }));
  $('#chart-pair').onchange = async event => {
    const symbol = event.target.value;
    const selected = (await invoke('list_watchlist')).find(p=>p.symbol===symbol);
    if (selected && wantsChart() && $('#chart-pair').value===symbol) await showPair(selected,'chart');
  };
  select.addEventListener('change', async () => {
    const selected = (await invoke('list_watchlist')).find(p => p.symbol === select.value);
    if (selected) showPair(selected).catch(f => { error.textContent = String(f); });
  });
  window.addEventListener('tick-quotes', event => { if (dialog.open) showQuote(event.detail); });
  $('#new-rule').addEventListener('click', () => openEditor());
  editor.addEventListener('cancel', event => { if (busy) event.preventDefault(); });
  for (const b of form.querySelectorAll('.segments button')) b.addEventListener('click', () => {
    if (busy || enabling || b.getAttribute('aria-pressed') === 'true') return;
    condition = alertCondition(condition, b.dataset);
    changeCondition();
  });
  target.addEventListener('input', () => changeCondition(350));
  $('#cancel-rule').addEventListener('click', () => {
    if (confirmation && !enabling && !busy) { changeCondition(); target.focus(); }
    else editor.close();
  });
  form.addEventListener('submit', event => {
    event.preventDefault();
    const edit = enabling ? {type:'setEnabled',id:editing.id,enabled:true} : editing
      ? {type:'update',id:editing.id,...condition,target:cleanTarget()} : {type:'add',...previewParams()};
    commit(edit, editing);
  });
  const historyDialog = $('#history-dialog'), history = $('#history'), historyEmpty = $('#history-empty'), historyError = $('#history-error');
  let activeRecord;
  const deliveryText = { pending:'Windows 通知待确认', sent:'Windows 通知已发送', failed:'Windows 通知发送失败' };
  window.tickRecords = (container, records) => {
    container.replaceChildren(...records.map(record => {
      const row = document.createElement('li');
      row.dataset.record = record.ruleId + '-' + record.timeMs;
      const label = document.createElement('strong');
      label.textContent = pairLabel(record.pair, false) + ' · ' + ruleLabel(record) + ' ' + signOf[record.comparison] + ' ' + format(record.target);
      const time = document.createElement('time'); time.textContent = when(record.timeMs);
      time.dateTime = new Date(record.timeMs).toISOString();
      const detail = document.createElement('small');
      detail.textContent = '触发价 ' + format(record.price) + ' ' + record.pair.quote + (record.recovered ? ' · 恢复后检测到' : '');
      if (record.delivery) detail.textContent += ' · ' + deliveryText[record.delivery];
      row.tabIndex = -1;
      if (container === history && row.dataset.record === activeRecord) row.setAttribute('aria-current','true');
      const basis = document.createElement('small'); basis.className = 'rule-source';
      basis.textContent = sourceLabel(record.pair, record.source);
      row.append(label,time,basis,detail);
      if(record.origin){
        const source=document.createElement('small');
        source.className='rule-origin';source.textContent=originText(record.origin, record.pair);row.append(source);
      }
      return row;
    }));
  };
  async function refreshHistory() {
    try {
      const records = await invoke('alert_history');
      historyError.textContent = '';
      historyEmpty.hidden = records.length > 0;
      $('#history-heading').textContent = '触发记录 · ' + records.length + ' 条';
      window.tickRecords(history, records);
      try {
        const result = await invoke('indicator_list');
        for (const event of result.history) {
          const li = document.createElement('li');
          li.dataset.record = 'i' + event.id + '-' + event.time;
          li.tabIndex = -1;
          if (li.dataset.record === activeRecord) li.setAttribute('aria-current','true');
          const title = document.createElement('strong'), detail = document.createElement('small');
          title.textContent = '指标 · ' + event.label;
          detail.textContent = when(event.time) + ' 收盘 ' + event.price + (event.level!=null?' · 原价位 '+event.level:'') +
            (event.recovered?' · 恢复检测':'') + ' · ' + event.delivery;
          li.append(title,detail);
          const next=records.find(r=>r.timeMs<event.time);
          history.insertBefore(li,next?history.querySelector('[data-record="'+next.ruleId+'-'+next.timeMs+'"]'):null);
        }
        const total = records.length + result.history.length;
        historyEmpty.hidden = total > 0;
        $('#history-heading').textContent = '触发记录 · ' + total + ' 条';
      } catch (e) { historyError.textContent = '指标记录不可用 · '+String(e); }
    } catch (failure) { historyError.textContent = String(failure); }
  }

  function refreshOpenDialogs() {
    if (document.hidden) return;
    if (dialog.open) refreshRules().catch((failure) => { error.textContent = String(failure); });
    if (historyDialog.open) refreshHistory();
  }

  function openHistory() {
    window.tickViews.open(historyDialog);
    refreshHistory();
  }
  $('#rules-history').addEventListener('click', openHistory);
  $('#open-history').addEventListener('click', openHistory);
  async function acceptActivation() {
    const key = await invoke('take_record_activation');
    if (!key) return;
    activeRecord = key.join('-');
    window.tickViews.open(historyDialog);
    await refreshHistory();
    const selected = history.querySelector('[aria-current="true"]');
    if (selected) { selected.scrollIntoView({block:'nearest'}); selected.focus({preventScroll:true}); }
    else historyError.textContent = '这条记录已超出最近保存的历史范围。';
  }
  window.__TAURI__.event.listen('record-activation', acceptActivation).then(acceptActivation)
    .catch(failure => { historyError.textContent = String(failure); });
  document.addEventListener('visibilitychange', refreshOpenDialogs);
  window.__TAURI__.event.listen('indicator-events', () => { if (historyDialog.open) refreshHistory(); });
  window.__TAURI__.event.listen('alerts-changed', refreshOpenDialogs)
    .catch((failure) => { error.textContent = String(failure); });
})();
