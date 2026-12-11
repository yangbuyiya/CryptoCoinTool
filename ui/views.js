(() => {
  const stack = [];
  let resize = Promise.resolve();

  function reveal() {
    const active = stack.at(-1)?.dialog;
    for (const dialog of document.querySelectorAll('dialog')) dialog.toggleAttribute('data-active', dialog === active);
    window.dispatchEvent(new Event('tick-panel-change'));
    const panel = active?.dataset.panel==='chart' && active.hasAttribute('data-focus')?'focus':active?.dataset.panel || 'quotes';
    resize = resize.then(() => window.__TAURI__.core.invoke('set_panel', { panel })).catch(failure => {
      const output = active?.querySelector('.error') ?? document.querySelector('#watchlist-error');
      output.textContent = String(failure);
    });
  }

  window.tickViews = {
    chartFocus(dialog,enabled) {
      dialog.toggleAttribute('data-focus',enabled);
      if(stack.at(-1)?.dialog===dialog && dialog.dataset.panel==='chart')reveal();
    },
    setPanel(dialog, panel) {
      if (dialog.dataset.panel === panel) return;
      dialog.dataset.panel = panel;
      if (stack.at(-1)?.dialog === dialog) reveal();
    },
    open(dialog) {
      if (dialog.open) {
        const index = stack.findIndex(entry => entry.dialog === dialog);
        if (index >= 0) for (const entry of stack.slice(index + 1).reverse()) entry.dialog.close();
        return;
      }
      stack.push({ dialog, opener: document.activeElement });
      dialog.showModal();
      reveal();
    }
  };
  document.addEventListener('close', event => {
    const index = stack.findIndex(entry => entry.dialog === event.target && !entry.dialog.open);
    if (index < 0) return;
    const [{ opener }] = stack.splice(index, 1);
    reveal();
    if (opener?.isConnected && (!stack.length || stack.at(-1).dialog.contains(opener))) {
      opener.focus({preventScroll:true});
    }
  }, true);
})();
