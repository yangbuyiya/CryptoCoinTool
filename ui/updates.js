(() => {
  const { invoke } = window.__TAURI__.core;
  const settingsButton = document.querySelector('#open-settings');
  const current = document.querySelector('#update-current');
  const checkButton = document.querySelector('#check-update');
  const downloadButton = document.querySelector('#download-update');
  const installButton = document.querySelector('#install-update');
  const confirmation = document.querySelector('#confirm-update');
  const transfer = document.querySelector('#update-transfer');
  const progress = document.querySelector('#update-progress');
  const received = document.querySelector('#update-received');
  const status = document.querySelector('#update-status');
  const notes = document.querySelector('#update-notes');
  const error = document.querySelector('#update-error');
  let state;
  let checking = false;
  let requestingDownload = false;
  let installing = false;

  const formatSize = bytes => bytes < 1024 * 1024
    ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / (1024 * 1024)).toFixed(1)} MB`;

  function render() {
    current.textContent = state ? `当前版本 ${state.currentVersion}` : '';
    const downloading = requestingDownload || state?.phase === 'downloading';
    const ready = state?.phase === 'ready';
    checkButton.disabled = checking || downloading || ready || installing || !state?.enabled;
    checkButton.textContent = state?.phase === 'checkFailed' ? '重试检查' : '检查更新';
    const available = Boolean(state?.version);
    settingsButton.toggleAttribute('data-update', available);
    settingsButton.title = available ? '窗口设置 · 有新版本' : '窗口设置';
    notes.hidden = !available || !state.notes;
    notes.textContent = available ? state.notes || '' : '';
    downloadButton.hidden = checking || state?.phase !== 'available' || downloading;
    downloadButton.textContent = state?.error ? '重试下载' : '下载更新';
    installButton.hidden = !ready || installing || !confirmation.hidden;
    transfer.hidden = !downloading;
    if (downloading) {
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
      status.textContent = '正在启动 Windows 安装程序…';
    } else if (ready) {
      status.textContent = `${state.version} 已下载并通过签名验证`;
    } else if (available) {
      status.textContent = [`可更新至 ${state.version}`, state.date].filter(Boolean).join(' · ');
    } else {
      status.textContent = state?.phase === 'current' ? '当前已是最新版本'
        : state && !state.enabled ? '此构建可从发布页手动更新' : '';
    }
    if (state?.phase === 'checkFailed') {
      error.textContent = '检查更新失败，请重试或打开发布页。';
    } else if (state?.error) {
      error.textContent = state.error;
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

  async function download() {
    if (requestingDownload || state?.phase !== 'available') return;
    requestingDownload = true;
    state = { ...state, error: null };
    error.textContent = '';
    render();
    try {
      state = await invoke('download_update');
    } catch (failure) {
      error.textContent = String(failure);
      state = await invoke('update_status').catch(() => state);
    } finally {
      requestingDownload = false;
      render();
    }
  }

  checkButton.addEventListener('click', () => check(false));
  downloadButton.addEventListener('click', download);
  installButton.addEventListener('click', () => {
    confirmation.hidden = false;
    render();
    document.querySelector('#update-later').focus();
  });
  document.querySelector('#update-later').addEventListener('click', () => {
    confirmation.hidden = true;
    render();
    installButton.focus();
  });
  document.querySelector('#settings-dialog').addEventListener('close', () => {
    confirmation.hidden = true;
    render();
  });
  document.querySelector('#update-now').addEventListener('click', async () => {
    if (confirmation.hidden || installing || state?.phase !== 'ready') return;
    installing = true;
    confirmation.hidden = true;
    error.textContent = '';
    render();
    try {
      await window.tickWindowSettingsSaved();
      await invoke('install_update', { version: state.version });
    } catch (failure) {
      error.textContent = String(failure);
    } finally {
      installing = false;
      render();
    }
  });
  window.__TAURI__.event.listen('update-progress', ({ payload }) => {
    if (requestingDownload) {
      state = payload;
      render();
    }
  });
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
