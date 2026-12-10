(() => {
  const { invoke } = window.__TAURI__.core;
  const top = document.querySelector('#keep-on-top');
  const opacity = document.querySelector('#opacity');
  const opacityValue = document.querySelector('#opacity-value');
  const settingsDialog = document.querySelector('#settings-dialog');
  const error = document.querySelector('#window-error');
  let committed;
  let pending = Promise.resolve();
  window.tickWindowSettingsSaved = () => pending;

  function applyOpacity() {
    document.documentElement.style.setProperty('--widget-opacity', Number(opacity.value) / 100);
    opacity.style.setProperty('--range-progress', ((Number(opacity.value) - 45) / 55 * 100) + '%');
    opacity.setAttribute('aria-valuetext', `${opacity.value}%`);
    opacityValue.value = `${opacity.value}%`;
  }

  function showSize(size) {
    for (const btn of settingsDialog.querySelectorAll('[data-width]')) {
      const width = Number(btn.dataset.width);
      btn.setAttribute('aria-pressed', String(size[0] === width && size[1] === (width === 312 ? 180 : 140)));
    }
  }
  function render(settings) {
    top.checked = settings.alwaysOnTop;
    document.querySelector('#toggle-pin').setAttribute('aria-pressed', String(top.checked));
    opacity.value = settings.opacity;
    applyOpacity();
  }

  function save() {
    const requested = { alwaysOnTop: top.checked, opacity: Number(opacity.value) };
    pending = pending.then(async () => {
      try {
        committed = await invoke('set_window_settings', requested);
        error.textContent = '';
      } catch (failure) {
        if (committed && top.checked === requested.alwaysOnTop && Number(opacity.value) === requested.opacity) {
          render(committed);
        }
        error.textContent = String(failure);
      }
    });
  }

  async function control(action) {
    await pending;
    try { await invoke('control_window', { action }); }
    catch (failure) {
      const output = settingsDialog.open ? error : document.querySelector('#watchlist-error');
      output.textContent = String(failure);
    }
  }

  document.querySelector('#open-settings').addEventListener('click', () => {
    showSize([innerWidth, innerHeight]);
    window.tickViews.open(settingsDialog);
  });
  for (const button of settingsDialog.querySelectorAll('[data-width]')) {
    button.addEventListener('click', async () => {
      const size = button.dataset.width === '312' ? [312,180] : [280,140];
      try { await invoke('set_quote_preset', { size }); showSize(size); }
      catch (failure) { error.textContent = String(failure); }
    });
  }
  for (const button of document.querySelectorAll('[data-close]')) {
    button.addEventListener('click', () => button.closest('dialog').close());
  }
  top.addEventListener('change', () => {
    document.querySelector('#toggle-pin').setAttribute('aria-pressed', String(top.checked));
    save();
  });
  document.querySelector('#toggle-pin').addEventListener('click', () => top.click());
  opacity.addEventListener('input', applyOpacity);
  opacity.addEventListener('change', save);
  document.querySelector('#minimize-window').addEventListener('click', () => control('minimize'));
  document.querySelector('#exit-window').addEventListener('click', () => control('exit'));
  invoke('window_settings').then((settings) => {
    committed = settings;
    render(settings);
  }).catch((failure) => { error.textContent = String(failure); });
})();
