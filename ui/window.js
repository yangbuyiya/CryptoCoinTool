(() => {
  const { invoke } = window.__TAURI__.core;
  const top = document.querySelector('#keep-on-top');
  const opacity = document.querySelector('#opacity');
  const error = document.querySelector('#window-error');
  let committed;
  let pending = Promise.resolve();

  function applyOpacity() {
    document.documentElement.style.setProperty('--widget-opacity', Number(opacity.value) / 100);
    opacity.setAttribute('aria-valuetext', `${opacity.value}%`);
  }

  function render(settings) {
    top.checked = settings.alwaysOnTop;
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
    catch (failure) { error.textContent = String(failure); }
  }

  top.addEventListener('change', save);
  opacity.addEventListener('input', applyOpacity);
  opacity.addEventListener('change', save);
  document.querySelector('#minimize-window').addEventListener('click', () => control('minimize'));
  document.querySelector('#exit-window').addEventListener('click', () => control('exit'));
  invoke('window_settings').then((settings) => {
    committed = settings;
    render(settings);
  }).catch((failure) => { error.textContent = String(failure); });
})();
