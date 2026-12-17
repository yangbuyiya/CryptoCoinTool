import { pairLabel, showSources } from './exchange.mjs';

(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = selector => document.querySelector(selector);
  const dialog = $('#rule-dialog'), editor = $('#editor-dialog'), form = $('#rule-form');
  const target = $('#rule-target'), warning = $('#rule-preview'), error = $('#rule-error');
  const list = $('#rules'), select = $('#rule-pair');
  const labels = { buy: '买入价', takeProfit: '止盈价', stopLoss: '止损价' };
  function ruleLabel(rule) {
    if (!rule.origin) return labels[rule.kind];
    const side = rule.origin.side === 'long' ? '做多' : '做空';
    return side + ({stop:'止损', tp1:'第一止盈', tp2:'第二止盈'})[rule.origin.level];
  }
  const signOf = { atOrBelow: '≤', atOrAbove: '≥' };
  const defaultComparison = { buy: 'atOrBelow', takeProfit: 'atOrAbove', stopLoss: 'atOrBelow' };
  const statuses = { enabled: '监测中', paused: '已暂停', triggered: '已触发' };
  const format = value => String(value).replace(/^(\d+)(.*)$/, (_, whole, fraction) => whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + fraction);
  const when = ms => new Date(ms).toLocaleString('sv-SE', { hour12: false }).slice(5,16);
  function originText(origin){
    if(!origin)return '';
    const stamp=new Date(origin.closedAtMs).toISOString().slice(0,16).replace('T',' ');
    return origin.interval+' 方案 · 收盘 '+stamp+' UTC';
  }
  let pair, quote, editing, kind, confirmation, enabling, busy = false, revision = 0;
  let drafting;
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
    quote = rows.find(r => r.symbol === pair?.symbol);
    $('#rule-price').textContent = quote?.price ?? '—';
    const change = $('#rule-change');
    change.textContent = quote?.change?.replace('-', '−') ?? '待报价';
    change.dataset.tone = !quote?.change || quote.stale || parseFloat(quote.change) === 0 ? 'neutral' : quote.negative ? 'down' : 'up';
    $('#rule-fresh').textContent = quote?.stale ? '非实时 · 保留最后有效价，行情过期暂停触发' : '仅用最新有效价判断，行情过期时暂停触发';
  }
  async function refreshRules() {
    if (!pair) return;
    const symbol = pair.symbol;
    const [rules, records] = await Promise.all([invoke('list_rules', {symbol}), invoke('alert_history')]);
    if (symbol !== pair?.symbol) return;
    window.dispatchEvent(new Event('chart-rules-changed'));
    $('#rule-empty').hidden = rules.length > 0;
    list.replaceChildren();
    for (const ruleKind of Object.keys(labels)) {
      const group = rules.filter(r => r.kind === ruleKind);
      if (!group.length) continue;
      const h = document.createElement('h3'); h.textContent = labels[ruleKind] + ' · ' + group.length + ' 档'; list.append(h);
      for (const rule of group) {
        const row = document.createElement('article'); row.className = 'tier'; row.dataset.status = rule.status; row.dataset.id = rule.id;
        const title = document.createElement('span'); title.textContent = ruleLabel(rule);
        const value = document.createElement('strong'); value.textContent = signOf[rule.comparison] + ' ' + format(rule.target) + ' USDT';
        const tag = document.createElement('span'); tag.className = 'tier-status'; tag.textContent = statuses[rule.status];
        const actions = document.createElement('div'); actions.className = 'tier-actions';
        actions.append(button('编辑', () => openEditor(rule)));
        actions.append(button(rule.status === 'enabled' ? '暂停' : '启用', () => commit({type:'setEnabled',id:rule.id,enabled:rule.status !== 'enabled'},rule)));
        actions.append(button('删除', () => commit({type:'delete',id:rule.id})));
        row.append(title,tag,value,actions);
        if(rule.origin){
          const source=document.createElement('small');
          source.className='rule-origin';source.textContent=originText(rule.origin);row.append(source);
        }
        const match = rule.status === 'triggered' && records.find(record => record.ruleId === rule.id);
        if (match) {
          const note = document.createElement('small'); note.textContent = '触发价 ' + format(match.price) + ' · ' + when(match.timeMs); row.append(note);
        }
        list.append(row);
      }
    }
  }
  function comparison() {
    return drafting?.comparison
      ?? (editing && kind === editing.kind ? editing.comparison : defaultComparison[kind]);
  }
  function selectKind(value) {
    kind = value;
    for (const b of form.querySelectorAll('[data-kind]')) {
      b.setAttribute('aria-pressed', String(b.dataset.kind === kind));
      b.disabled = enabling || Boolean(drafting || editing?.origin);
    }
    $('#editor-heading').textContent = (enabling ? '启用' : editing ? '编辑' : '新增')
      + (drafting ? drafting.title : editing?.origin ? ruleLabel(editing) : labels[kind]) + '档位';
    $('#editor-direction').textContent = '触发方向 ' + signOf[comparison()];
    $('#editor-origin').textContent=originText(drafting?.origin??editing?.origin);
  }
  function openEditor(rule, enable = false) {
    drafting = undefined;
    editing = rule; enabling = enable; confirmation = undefined; revision++;
    $('#editor-error').textContent = ''; warning.hidden = true;
    $('#editor-pair').textContent = pairLabel(pair, withSources);
    target.value = rule ? format(rule.target) : ''; target.readOnly = enable;
    selectKind(rule?.kind || 'buy'); updateActions();
    window.tickViews.open(editor);
    if (!enable) target.focus();
    if (!enable) preview();
  }
  function openDraft(draft) {
    if (!pair || draft.symbol !== pair.symbol) return;
    drafting = draft; editing = undefined; enabling = false; confirmation = undefined; revision++;
    $('#editor-error').textContent = ''; warning.hidden = true;
    $('#editor-pair').textContent = pairLabel(pair, withSources);
    target.value = draft.target; target.readOnly = false;
    selectKind(draft.kind); updateActions();
    window.tickViews.open(editor);
    target.focus();
    preview();
  }
  window.addEventListener('trend-set-alert', event => openDraft(event.detail));
  window.addEventListener('chart-edit-alert',async ({detail})=>{
    if(!wantsChart() || pair.symbol!==detail.symbol)return;
    const rules=await invoke('list_rules',{symbol:detail.symbol});
    const rule=rules.find(r=>r.id===detail.id && r.status==='enabled');
    if(rule && wantsChart() && pair.symbol===detail.symbol)openEditor(rule);
    else await refreshRules();
  });
  function updateActions() {
    $('#cancel-rule').textContent = confirmation ? '返回修改' : '取消';
    $('#submit-rule').textContent = confirmation ? '仍然保存并触发' : '保存档位';
    $('#submit-rule').classList.toggle('warn-action', Boolean(confirmation));
  }
  function cleanTarget() {
    const value = target.value.trim();
    return /^\d{1,3}(,\d{3})+(\.\d+)?$/.test(value) ? value.replaceAll(',', '') : value;
  }
  function explain(price) {
    warning.hidden = false;
    warning.querySelector('p').textContent = (price || quote?.price || '') + ' ' + signOf[comparison()] + ' ' + format(cleanTarget()) + '，保存或重新启用后该档会立即触发一次并写入记录。';
  }
  async function preview() {
    const seq = ++revision;
    if (confirmation || enabling) return;
    warning.hidden = true;
    if (!cleanTarget() || (editing && editing.status !== 'enabled')) return;
    try {
      const met = await invoke('preview_rule', {symbol:pair.symbol, kind, target:cleanTarget(),
        comparison: comparison(), origin: drafting?.origin ?? editing?.origin ?? null});
      if (met && seq === revision && !confirmation) explain();
    } catch { /* Invalid or incomplete input is checked on submit. */ }
  }
  async function commit(edit, rule) {
    if (busy) return;
    busy = true;
    const out = editor.open ? $('#editor-error') : error; out.textContent = '';
    try {
      const result = await invoke('edit_rule', {edit, confirmation:editor.open ? confirmation : null});
      if (result.status === 'confirm') {
        if (!editor.open) openEditor(rule,true);
        confirmation = result.token; revision++; explain(result.price); updateActions(); return;
      }
      if (editor.open) editor.close();
      await refreshRules();
    } catch (failure) { out.textContent = String(failure); }
    finally { busy = false; }
  }
  async function showPair(selected, next='rules') {
    if (selected.symbol !== pair?.symbol) {
      list.replaceChildren();
      $('#rule-empty').hidden = true;
      showQuote([]);
    }
    pair = selected; error.textContent = '';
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
  for (const b of form.querySelectorAll('[data-kind]')) b.addEventListener('click', () => { confirmation = undefined; selectKind(b.dataset.kind); updateActions(); preview(); });
  target.addEventListener('input', () => { confirmation = undefined; updateActions(); preview(); });
  $('#cancel-rule').addEventListener('click', () => {
    if (confirmation && !enabling) { confirmation = undefined; revision++; warning.hidden = true; updateActions(); target.focus(); }
    else editor.close();
  });
  form.addEventListener('submit', event => {
    event.preventDefault();
    const edit = enabling ? {type:'setEnabled',id:editing.id,enabled:true} : editing
      ? {type:'update',id:editing.id,kind,target:cleanTarget()} : {type:'add',symbol:pair.symbol,kind,target:cleanTarget(),
        comparison: drafting?.comparison ?? null, origin: drafting?.origin ?? null};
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
      label.textContent = pairLabel(record.pair) + ' · ' + ruleLabel(record) + ' ' + signOf[record.comparison] + ' ' + format(record.target);
      const time = document.createElement('time'); time.textContent = when(record.timeMs);
      time.dateTime = new Date(record.timeMs).toISOString();
      const detail = document.createElement('small');
      detail.textContent = '触发价 ' + format(record.price) + ' ' + record.pair.quote + (record.recovered ? ' · 恢复后检测到' : '');
      if (record.delivery) detail.textContent += ' · ' + deliveryText[record.delivery];
      row.tabIndex = -1;
      if (container === history && row.dataset.record === activeRecord) row.setAttribute('aria-current','true');
      row.append(label,time,detail);
      if(record.origin){
        const source=document.createElement('small');
        source.className='rule-origin';source.textContent=originText(record.origin);row.append(source);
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
  window.__TAURI__.event.listen('alerts-changed', refreshOpenDialogs)
    .catch((failure) => { error.textContent = String(failure); });
})();
