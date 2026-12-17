(() => {
  const { invoke } = window.__TAURI__.core;
  const top = document.querySelector('#keep-on-top');
  const opacity = document.querySelector('#opacity');
  const globalOpacity = document.querySelector('#global-opacity');
  const freeResize = document.querySelector('#free-resize');
  const opacityValue = document.querySelector('#opacity-value');
  const showChange = document.querySelector('#show-change');
  const source = document.querySelector('#market-source');
  const settingsDialog = document.querySelector('#settings-dialog');
  const error = document.querySelector('#window-error');
  let committed;
  let pending = Promise.resolve();
  window.tickWindowSettingsSaved = () => pending;

  let savedSource = source.value;
  function marketSource(exchange) {
    source.disabled = true;
    pending = pending.then(async () => {
      try {
        savedSource = await invoke('market_source', { exchange });
        error.textContent = '';
      } catch (failure) {
        error.textContent = String(failure);
      } finally {
        source.value = savedSource;
        source.disabled = false;
      }
    });
  }
  marketSource();
  source.addEventListener('change', () => marketSource(source.value));

  function applyOpacity() {
    const value = Number(opacity.value);
    const style = document.documentElement.style;
    style.setProperty('--widget-opacity', globalOpacity.checked ? 1 : value / 100);
    style.setProperty('--window-opacity', globalOpacity.checked ? value / 100 : 1);
    opacity.style.setProperty('--range-progress', ((value - 45) / 55 * 100) + '%');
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
    globalOpacity.checked = settings.globalOpacity;
    freeResize.checked = settings.freeResize;
    freeResize.disabled = stealthMode();
    applyOpacity();
  }

  // 非默认展示模式下窗口尺寸由内容申报，禁用自由缩放与预设尺寸控件。
  function stealthMode() {
    return Boolean(displayCommitted) && displayCommitted.presentation !== 'default';
  }

  function save() {
    const requested = {
      alwaysOnTop: top.checked,
      opacity: Number(opacity.value),
      globalOpacity: globalOpacity.checked,
      freeResize: freeResize.checked,
    };
    pending = pending.then(async () => {
      try {
        committed = await invoke('set_window_settings', requested);
        error.textContent = '';
      } catch (failure) {
        if (committed && top.checked === requested.alwaysOnTop && Number(opacity.value) === requested.opacity
          && globalOpacity.checked === requested.globalOpacity && freeResize.checked === requested.freeResize) {
          render(committed);
        }
        error.textContent = String(failure);
      }
    });
  }

  let displayCommitted;
  function renderDisplay(prefs) {
    displayCommitted = prefs;
    showChange.checked = prefs.showChange;
    document.body.dataset.showChange = String(prefs.showChange);
    freeResize.disabled = stealthMode();
    for (const button of settingsDialog.querySelectorAll('[data-width]')) button.disabled = stealthMode();
  }

  function saveDisplay() {
    const requested = {
      showChange: showChange.checked,
      presentation: document.documentElement.dataset.presentation ?? 'default',
    };
    pending = pending.then(async () => {
      try {
        renderDisplay(await invoke('set_display_prefs', { prefs: requested }));
        error.textContent = '';
      } catch (failure) {
        if (displayCommitted) renderDisplay(displayCommitted);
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

  const settingsHome = document.querySelector('#settings-home');
  const settingsViews = Object.fromEntries(
    [...settingsDialog.querySelectorAll('.settings-view')].map(section => [section.dataset.view, section]),
  );
  const menuButtons = Object.fromEntries(
    [...settingsDialog.querySelectorAll('.menu-row')].map(button => [button.dataset.view, button]),
  );
  function showView(name) {
    settingsHome.hidden = name !== 'home';
    for (const [key, section] of Object.entries(settingsViews)) section.hidden = key !== name;
  }
  for (const button of settingsDialog.querySelectorAll('.menu-row')) {
    button.addEventListener('click', () => {
      showView(button.dataset.view);
      settingsViews[button.dataset.view].querySelector('.settings-back').focus();
    });
  }
  for (const back of settingsDialog.querySelectorAll('.settings-back')) {
    back.addEventListener('click', () => {
      const from = back.closest('.settings-view').dataset.view;
      showView('home');
      menuButtons[from].focus();
    });
  }
  settingsDialog.addEventListener('close', () => {
    showView('home');
    const details = document.querySelector('#update-details');
    if (details) details.open = false;
  });
  window.tickSettingsView = name => showView(name);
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
  globalOpacity.addEventListener('change', () => {
    applyOpacity();
    save();
  });
  freeResize.addEventListener('change', save);
  showChange.addEventListener('change', saveDisplay);

  // —— 老板键录制（显示页）——
  const bossButton = document.querySelector('#boss-hotkey');
  let bossSaved = '';
  let recording = false;
  const isMac = /Mac|iPhone|iPad/.test(navigator.platform || '');
  function formatHotkey(shortcut) {
    const map = {
      CmdOrCtrl: isMac ? '⌘' : 'Ctrl', Cmd: isMac ? '⌘' : 'Win', Command: isMac ? '⌘' : 'Win',
      Super: isMac ? '⌘' : 'Win', Meta: isMac ? '⌘' : 'Win', Control: 'Ctrl', Ctrl: 'Ctrl',
      Alt: isMac ? '⌥' : 'Alt', Option: isMac ? '⌥' : 'Alt', Shift: isMac ? '⇧' : 'Shift',
    };
    return shortcut.split('+')
      .map(part => map[part.trim()] ?? part.trim().replace(/^(Key|Digit)/, ''))
      .join(isMac ? '' : '+');
  }
  function paintHotkey(value) { bossButton.textContent = formatHotkey(value); }
  function stopRecording(restore = bossSaved) {
    recording = false;
    bossButton.removeAttribute('aria-pressed');
    paintHotkey(restore);
  }
  async function submitHotkey(combo) {
    stopRecording(combo);
    try {
      await invoke('set_boss_hotkey', { hotkey: combo });
      bossSaved = combo;
      paintHotkey(combo);
      error.textContent = '';
    } catch (failure) {
      stopRecording();
      error.textContent = String(failure);
    }
  }
  bossButton.addEventListener('click', () => {
    if (recording) { stopRecording(); return; }
    recording = true;
    bossButton.setAttribute('aria-pressed', 'true');
    bossButton.textContent = '按下组合…';
    bossButton.focus();
  });
  document.addEventListener('keydown', event => {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') { stopRecording(); return; }
    const mods = [];
    if (event.metaKey) mods.push('Cmd');
    if (event.ctrlKey) mods.push('Ctrl');
    if (event.altKey) mods.push('Alt');
    if (event.shiftKey) mods.push('Shift');
    // 只按了修饰键或修饰键不足两个时保持录制态，等完整组合。
    if (mods.length < 2 || /^(Control|Alt|Meta|Shift)(Left|Right)$/.test(event.code)) return;
    submitHotkey([...mods, event.code].join('+'));
  }, true);
  document.querySelector('#minimize-window').addEventListener('click', () => control('minimize'));
  document.querySelector('#exit-window').addEventListener('click', () => control('exit'));
  invoke('window_settings').then((settings) => {
    committed = settings;
    render(settings);
    paintHotkey(settings.bossHotkey ?? 'CmdOrCtrl+Alt+KeyH');
    bossSaved = settings.bossHotkey ?? 'CmdOrCtrl+Alt+KeyH';
  }).catch((failure) => { error.textContent = String(failure); });
  invoke('display_prefs').then(renderDisplay).catch((failure) => { error.textContent = String(failure); });
  window.__TAURI__.event.listen('presentation-changed', ({ payload }) => {
    if (displayCommitted) renderDisplay({ ...displayCommitted, presentation: payload });
  });
})();
