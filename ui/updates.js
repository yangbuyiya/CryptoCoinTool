(() => {
  const { invoke } = window.__TAURI__.core;
  const settingsButton = document.querySelector('#open-settings');
  const current = document.querySelector('#update-current');
  const checkButton = document.querySelector('#check-update');
  const status = document.querySelector('#update-status');
  const notes = document.querySelector('#update-notes');
  const error = document.querySelector('#update-error');
  let state;
  let checking = false;

  function render() {
    current.textContent = state ? `当前版本 ${state.currentVersion}` : '';
    checkButton.disabled = checking || !state?.enabled;
    checkButton.textContent = state?.phase === 'checkFailed' ? '重试检查' : '检查更新';
    const available = state?.phase === 'available';
    settingsButton.toggleAttribute('data-update', available);
    settingsButton.title = available ? '窗口设置 · 有新版本' : '窗口设置';
    notes.hidden = !available || !state.notes;
    notes.textContent = available ? state.notes || '' : '';
    if (checking) {
      status.textContent = '正在检查更新…';
    } else if (available) {
      status.textContent = [`可更新至 ${state.version}`, state.date].filter(Boolean).join(' · ');
    } else {
      status.textContent = state?.phase === 'current' ? '当前已是最新版本'
        : state && !state.enabled ? '此构建可从发布页手动更新' : '';
    }
    if (state?.phase === 'checkFailed') {
      error.textContent = '检查更新失败，请重试或打开发布页。';
    }
  }

  async function check(silent) {
    if (checking || !state?.enabled) return;
    checking = true;
    error.textContent = '';
    render();
    try {
      state = await invoke('check_updates', { silent });
    } catch {
      if (!silent) error.textContent = '检查更新失败，请重试或打开发布页。';
    } finally {
      checking = false;
      render();
    }
  }

  checkButton.addEventListener('click', () => check(false));
  document.querySelector('#update-releases').addEventListener('click', async () => {
    try { await invoke('open_update_releases'); }
    catch (failure) { error.textContent = String(failure); }
  });
  invoke('update_status').then(initial => {
    state = initial;
    render();
    requestAnimationFrame(() => requestAnimationFrame(() => check(true)));
  }).catch(() => {
    error.textContent = '无法读取当前版本。';
  });
})();
