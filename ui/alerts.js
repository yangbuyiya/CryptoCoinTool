(() => {
  const { invoke } = window.__TAURI__.core;
  const dialog = document.querySelector('#rule-dialog');
  const list = document.querySelector('#rules');
  const empty = document.querySelector('#rule-empty');
  const form = document.querySelector('#rule-form');
  const kind = document.querySelector('#rule-kind');
  const target = document.querySelector('#rule-target');
  const submit = document.querySelector('#submit-rule');
  const cancel = document.querySelector('#cancel-rule');
  const preview = document.querySelector('#rule-preview');
  const error = document.querySelector('#rule-error');
  const historyDialog = document.querySelector('#history-dialog');
  const history = document.querySelector('#history');
  const historyEmpty = document.querySelector('#history-empty');
  const historyError = document.querySelector('#history-error');
  const timeFormat = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium', timeStyle: 'medium' });
  const labels = { buy: '跌到 ≤', takeProfit: '止盈 ≥' };
  const statuses = { enabled: '监测中', paused: '已暂停', triggered: '已触发' };
  let pair;
  let editing;
  let pendingEnable;
  let confirmation;
  let saving = false;
  let revision = 0;

  function resetForm() {
    editing = undefined;
    confirmation = undefined;
    pendingEnable = undefined;
    form.reset();
    cancel.hidden = true;
    cancel.textContent = '取消编辑';
    submit.textContent = '添加提醒';
    preview.textContent = '';
    revision += 1;
  }

  async function getPreview(ruleKind, price) {
    return invoke('preview_rule', { symbol: pair.symbol, kind: ruleKind, target: price });
  }

  async function refreshPreview() {
    const current = ++revision;
    const price = target.value.trim();
    if (!price || pendingEnable || (editing && editing.status !== 'enabled')) {
      preview.textContent = '';
      return;
    }
    try {
      const met = await getPreview(kind.value, price);
      if (current === revision) preview.textContent = met ? '当前价已达到，保存后会触发提醒。' : '';
    } catch {
      if (current === revision) preview.textContent = '';
    }
  }

  function button(label, onClick) {
    const node = document.createElement('button');
    node.type = 'button';
    node.textContent = label;
    node.addEventListener('click', onClick);
    return node;
  }

  async function refreshRules() {
    const symbol = pair.symbol;
    const rules = await invoke('list_rules', { symbol });
    if (pair.symbol !== symbol) return;
    empty.hidden = rules.length > 0;
    list.replaceChildren(...rules.map((rule) => {
      const row = document.createElement('li');
      row.className = 'rule-row';
      const label = document.createElement('strong');
      label.textContent = `${labels[rule.kind]} ${rule.target} USDT`;
      const status = document.createElement('span');
      status.className = 'muted';
      status.textContent = statuses[rule.status];
      const actions = document.createElement('div');
      actions.className = 'row-actions';
      const enabled = rule.status === 'enabled';
      actions.append(
        button('编辑', () => {
          resetForm();
          editing = rule;
          kind.value = rule.kind;
          target.value = rule.target;
          submit.textContent = '保存修改';
          cancel.hidden = false;
          target.focus();
          refreshPreview();
        }),
        button(enabled ? '暂停' : '启用', async () => {
          if (enabled) {
            await apply({ type: 'setEnabled', id: rule.id, enabled: false });
            return;
          }
          try {
            if (await getPreview(rule.kind, rule.target)) {
              resetForm();
              pendingEnable = rule;
              target.value = rule.target;
              kind.value = rule.kind;
              preview.textContent = '当前价已达到，启用后会触发提醒。';
              submit.textContent = '确认启用';
              cancel.hidden = false;
              cancel.textContent = '取消';
              submit.focus();
            } else {
              await apply({ type: 'setEnabled', id: rule.id, enabled: true });
            }
          } catch (failure) {
            error.textContent = String(failure);
          }
        }),
        button('删除', () => apply({ type: 'delete', id: rule.id })),
      );
      row.append(label, status, actions);
      return row;
    }));
  }

  async function apply(edit) {
    if (saving) return;
    saving = true;
    error.textContent = '';
    try {
      const result = await invoke('edit_rule', { edit, confirmation });
      if (result.status === 'confirm') {
        confirmation = result.token;
        preview.textContent = `当前价 ${result.price} 已满足触发条件。`;
        submit.textContent = '仍然保存并触发';
        cancel.hidden = false;
        return;
      }
      resetForm();
      await refreshRules();
    } catch (failure) {
      error.textContent = String(failure);
    } finally {
      saving = false;
    }
  }

  window.addEventListener('edit-alerts', async (event) => {
    pair = event.detail;
    resetForm();
    error.textContent = '';
    list.replaceChildren();
    empty.hidden = true;
    document.querySelector('#rule-heading').textContent = `${pair.base}/${pair.quote} 价格提醒`;
    if (!dialog.open) window.tickViews.open(dialog);
    try { await refreshRules(); } catch (failure) { error.textContent = String(failure); }
  });
  cancel.addEventListener('click', resetForm);
  form.addEventListener('input', () => {
    confirmation = undefined;
    if (pendingEnable) resetForm();
    else refreshPreview();
  });
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    if (pendingEnable) {
      apply({ type: 'setEnabled', id: pendingEnable.id, enabled: true });
    } else if (editing) {
      apply({ type: 'update', id: editing.id, kind: kind.value, target: target.value });
    } else {
      apply({ type: 'add', symbol: pair.symbol, kind: kind.value, target: target.value });
    }
  });

  async function refreshHistory() {
    try {
      const records = await invoke('alert_history');
      historyError.textContent = '';
      historyEmpty.hidden = records.length > 0;
      history.replaceChildren(...records.map((record) => {
        const row = document.createElement('li');
        row.className = 'rule-row';
        const label = document.createElement('strong');
        label.textContent = `${record.pair.base}/${record.pair.quote} ${labels[record.kind]} ${record.target}`;
        const detail = document.createElement('span');
        detail.className = 'muted';
        detail.textContent = `触发价 ${record.price} · ${timeFormat.format(record.timeMs)}${record.recovered ? ' · 恢复后检测到' : ''}`;
        row.append(label, detail);
        return row;
      }));
    } catch (failure) {
      historyError.textContent = String(failure);
    }
  }

  function refreshOpenDialogs() {
    if (document.hidden) return;
    if (dialog.open) refreshRules().catch((failure) => { error.textContent = String(failure); });
    if (historyDialog.open) refreshHistory();
  }

  document.querySelector('#open-history').addEventListener('click', () => {
    window.tickViews.open(historyDialog);
    refreshHistory();
  });
  document.addEventListener('visibilitychange', refreshOpenDialogs);
  window.__TAURI__.event.listen('alerts-changed', refreshOpenDialogs)
    .catch((failure) => { error.textContent = String(failure); });
})();
