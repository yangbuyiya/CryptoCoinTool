const fields = {
  entry: '开仓均价', pnl: '多空与浮盈亏', tp: '止盈',
  sl: '止损', liquidation: '预估强平', orders: '当前挂单',
};

let prefs, reader, notify, loading;
function publish() {
  reader?.();
  notify?.(prefs);
}

export function observeAccountSettings(callback) {
  notify = callback;
  callback(prefs);
  loading?.();
}

// 只读写开关布尔值。账户连接状态和投影都不保存在这里。
export function installAccountSettings(invoke) {
  const host = document.querySelector('.settings-view[data-view="display"]');
  const section = document.createElement('div');
  section.id = 'account-chart-settings';
  section.innerHTML = `
    <label class="pref-line"><span>K 线显示账户图层<small>仅限 OKX 永续实时图，独立于小窗持仓</small></span>
      <input id="show-chart-account" type="checkbox" role="switch" disabled></label>
    <div class="account-chart-options" hidden></div>
    <p class="error" role="alert"></p>`;
  host.append(section);
  const list = section.querySelector('.account-chart-options');
  const error = section.querySelector('.error');
  const checks = { enabled: section.querySelector('#show-chart-account') };
  for (const [id, text] of Object.entries(fields)) {
    const label = document.createElement('label');
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.id = 'chart-account-' + id;
    label.append(box, text);
    list.append(label);
    checks[id] = box;
  }
  let pending = false;
  reader = () => {
    list.hidden = !prefs?.enabled;
    for (const [id, box] of Object.entries(checks)) {
      box.checked = Boolean(prefs?.[id]);
      box.disabled = pending || !prefs;
    }
  };
  async function persist(next) {
    pending = true;
    error.textContent = '';
    reader();
    // 配置更新中优先撤下私有内容，等后端确认保存后再允许访问。
    notify?.(undefined);
    try {
      prefs = await invoke('account_chart_preferences', next ? { prefs: next } : {});
    } catch (failure) {
      error.textContent = typeof failure === 'string' && /^(账户|无法)/.test(failure)
        ? failure : '账户图层偏好暂时不可用，请重试';
      if (prefs && next) {
        prefs = { ...prefs, enabled: false };
        error.textContent += '。本次已隐藏，重启后可能恢复原设置。';
      }
    } finally {
      pending = false;
      publish();
    }
  }
  for (const [id, box] of Object.entries(checks)) {
    box.onchange = () => persist({ ...prefs, [id]: box.checked });
  }
  loading = () => { if (!prefs && !pending) persist(); };
  document.getElementById('menu-display').addEventListener('click', loading);
}
