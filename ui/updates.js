(() => {
  const { invoke } = window.__TAURI__.core;
  const settingsButton = document.querySelector('#open-settings');
  const menuUpdates = document.querySelector('#menu-updates');
  const current = document.querySelector('#update-current');
  const checkButton = document.querySelector('#check-update');
  const applyButton = document.querySelector('#apply-update');
  const restartNote = document.querySelector('#update-restart-note');
  const transfers = document.querySelectorAll('.update-transfer');
  const status = document.querySelector('#update-status');
  const notes = document.querySelector('#update-notes');
  const details = document.querySelector('#update-details');
  const error = document.querySelector('#update-error');
  const banner = document.querySelector('#update-banner');
  const bannerStatus = document.querySelector('#update-banner-status');
  const bannerError = document.querySelector('#update-banner-error');
  const bannerActions = banner.querySelector('.update-banner-actions');
  const bannerNote = banner.querySelector('.update-banner-note');
  const applyBanner = document.querySelector('#apply-banner-update');
  const viewNotes = document.querySelector('#view-update-notes');
  const bannerReleases = document.querySelector('#banner-update-releases');
  const dismissBanner = document.querySelector('#dismiss-update');
  let state;
  let checking = false;
  let applying = false;
  let dismissedVersion;
  let localError = '';

  const formatSize = bytes => bytes < 1024 * 1024
    ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / (1024 * 1024)).toFixed(1)} MB`;

  function render() {
    current.textContent = state ? `当前版本 ${state.currentVersion}` : '';
    const downloading = state?.phase === 'downloading';
    const installing = state?.phase === 'installing';
    const installFailed = state?.phase === 'installFailed';
    const canApply = state?.phase === 'available' || installFailed;
    checkButton.disabled = checking || applying || downloading || installing || installFailed || !state?.enabled;
    checkButton.textContent = state?.phase === 'checkFailed' ? '重试检查' : '检查更新';
    const available = Boolean(state?.version);
    const busy = applying || downloading || installing;
    const failed = state?.error || localError;
    settingsButton.toggleAttribute('data-update', available);
    settingsButton.title = available ? '窗口设置 · 有新版本' : '窗口设置';
    menuUpdates.toggleAttribute('data-update', available);
    details.hidden = !available;
    notes.textContent = available ? state.notes || '这个版本暂无发布说明。' : '';
    applyButton.hidden = !canApply || checking;
    applyButton.disabled = busy;
    applyButton.textContent = failed ? '重试更新并重启' : '更新并重启';
    restartNote.hidden = !canApply;
    for (const transfer of transfers) {
      transfer.hidden = !downloading;
      if (!downloading) continue;
      const progress = transfer.querySelector('progress');
      const received = transfer.querySelector('span');
      const loaded = state?.received || 0;
      if (state?.total > 0) {
        const percent = Math.min(99, Math.floor(loaded / state.total * 100));
        progress.max = 100;
        progress.value = percent;
        received.textContent = `${formatSize(loaded)} / ${formatSize(state.total)} · ${percent}%`;
      } else {
        progress.removeAttribute('value');
        received.textContent = formatSize(loaded);
      }
    }
    if (checking) {
      status.textContent = '正在检查更新…';
    } else if (downloading) {
      status.textContent = `正在下载 ${state.version}…`;
    } else if (installing) {
      status.textContent = `${state.version} 已通过验签，正在启动安装…`;
    } else if (applying) {
      status.textContent = '正在准备更新…';
    } else if (installFailed) {
      status.textContent = `${state.version} 已通过签名验证，可以重试安装`;
    } else if (available) {
      status.textContent = [`可更新至 ${state.version}`, state.date].filter(Boolean).join(' · ');
    } else {
      status.textContent = state?.phase === 'current' ? '当前已是最新版本'
        : state && !state.enabled ? '此构建可从发布页手动更新' : '';
    }
    error.textContent = failed || (state?.phase === 'checkFailed' ? '检查更新失败，请重试或打开发布页。' : '');
    banner.hidden = !available || (!busy && dismissedVersion === state.version);
    bannerStatus.textContent = busy || installFailed
      ? status.textContent
      : available ? `发现新版 · ${state.currentVersion} → ${state.version}` : '';
    bannerError.textContent = available ? failed || '' : '';
    bannerActions.hidden = !canApply || busy || checking;
    bannerNote.hidden = bannerActions.hidden;
    applyBanner.textContent = applyButton.textContent;
    viewNotes.hidden = Boolean(failed);
    bannerReleases.hidden = !failed;
  }

  async function check(silent) {
    if (checkButton.disabled) return;
    checking = true;
    localError = '';
    render();
    try {
      state = await invoke('check_updates', { silent });
    } catch {
      if (!silent) localError = '检查更新失败，请重试或打开发布页。';
    } finally {
      checking = false;
      render();
    }
  }

  async function apply() {
    if (applying || checking || !['available', 'installFailed'].includes(state?.phase)) return;
    const version = state.version;
    applying = true;
    dismissedVersion = undefined;
    state = { ...state, error: null };
    localError = '';
    render();
    try {
      await window.tickWindowSettingsSaved();
      state = await invoke('apply_update', { version });
    } catch (failure) {
      localError = String(failure);
      state = await invoke('update_status').catch(() => state);
    } finally {
      applying = false;
      render();
    }
  }

  checkButton.addEventListener('click', () => check(false));
  applyButton.addEventListener('click', apply);
  applyBanner.addEventListener('click', apply);
  dismissBanner.addEventListener('click', () => {
    dismissedVersion = state.version;
    localError = '';
    settingsButton.focus();
    render();
  });
  viewNotes.addEventListener('click', () => {
    settingsButton.click();
    window.tickSettingsView?.('updates');
    details.open = true;
    details.querySelector('summary').focus();
  });
  async function openReleases() {
    try { await invoke('open_update_releases'); }
    catch (failure) { localError = String(failure); render(); }
  }
  bannerReleases.addEventListener('click', openReleases);
  document.querySelector('#update-releases').addEventListener('click', openReleases);
  window.__TAURI__.event.listen('update-progress', ({ payload }) => {
    if (applying) {
      state = payload;
      render();
    }
  });
  invoke('update_status').then(initial => {
    state = initial;
    render();
    requestAnimationFrame(() => requestAnimationFrame(() => check(true)));
  }).catch(() => {
    localError = '无法读取当前版本。';
    render();
  });
})();
