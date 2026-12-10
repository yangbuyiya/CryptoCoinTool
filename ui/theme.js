(() => {
  const storageKey = 'tick-theme';
  const root = document.documentElement;

  try {
    // Restore the appearance before the stylesheet is applied.
    root.dataset.theme = localStorage.getItem(storageKey) === 'light' ? 'light' : 'dark';
  } catch {
    root.dataset.theme = 'dark';
  }

  document.addEventListener('DOMContentLoaded', () => {
    const button = document.querySelector('#toggle-theme');

    function updateLabel() {
      button.title = root.dataset.theme === 'light' ? '切换到暗色主题' : '切换到浅色主题';
      button.setAttribute('aria-label', button.title);
    }

    button.addEventListener('click', () => {
      root.dataset.theme = root.dataset.theme === 'light' ? 'dark' : 'light';
      updateLabel();
      try {
        localStorage.setItem(storageKey, root.dataset.theme);
      } catch {
        // The selected theme still applies for the current session.
      }
    });
    updateLabel();
  });
})();
