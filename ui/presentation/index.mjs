// 展示模式管理器：模式注册与按需加载、报价转发、悬停卡片状态机、
// 尺寸申报、未读标记与老板键复位。每种模式一个文件，见 modes/。
import { renderCard } from './card.mjs';

const MODE_LOADERS = {
  subtle: () => import('./modes/subtle.mjs'),
  strip: () => import('./modes/strip.mjs'),
  trace: () => import('./modes/trace.mjs'),
};

const { invoke } = window.__TAURI__.core;
const error = document.querySelector('#window-error');

// 挂载点：收起态与卡片两个容器，挂在 main 末尾。
const root = document.createElement('div');
root.id = 'presentation';
root.hidden = true;
document.querySelector('main').append(root);
const collapsed = document.createElement('div');
collapsed.className = 'pres-collapsed';
const cardEl = document.createElement('div');
cardEl.className = 'pres-card';
cardEl.hidden = true;
root.append(collapsed, cardEl);

let current = '';
let active = null;
let rows = [];
let unread = new Set();
let cardOpen = false;
let dialogOpen = false;
let collapseTimer = 0;
let sizeTimer = 0;
let signature = '';

const ctx = {
  rows: () => rows,
  unread,
  /** 从卡片打开某币种的详情页。 */
  openPair({symbol, base, exchange}) {
    unread.delete(symbol);
    window.dispatchEvent(
      new CustomEvent('edit-alerts', { detail: { symbol, base, exchange, quote: 'USDT' } }),
    );
  },
  openManage() {
    document.querySelector('#open-search').click();
  },
  toggleTheme() {
    document.querySelector('#toggle-theme').click();
  },
  openAlerts() {
    document.querySelector('#open-alerts').click();
  },
  openSettings() {
    document.querySelector('#open-settings').click();
  },
  /** 尺寸偏好与显示偏好的本地记忆。 */
  remember: (key, value) => localStorage.setItem(key, value),
  recall: (key) => localStorage.getItem(key),
};

// —— 尺寸申报：内容由前端测量，后端保持右上角不动 ——

// 用宏任务合并同一轮的多次调用；读取 offsetWidth 会强制同步布局，
// 测量值即时正确，无需等待渲染帧。
function declareSize() {
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(() => {
    sizeTimer = 0;
    if (current === 'default' || cardOpen || dialogOpen || !active) return;
    // scrollWidth 兜底内容溢出（如超长价格），避免裁字。
    const width = Math.ceil(Math.max(collapsed.offsetWidth, collapsed.scrollWidth));
    const height = Math.ceil(Math.max(collapsed.offsetHeight, collapsed.scrollHeight));
    if (!width || !height) return;
    const next = `${current}:${rows.length}:${width}x${height}`;
    if (next === signature) return;
    signature = next;
    invoke('fit_presentation', { size: [width, height] }).catch((failure) => {
      console.warn('fit_presentation', failure);
    });
  }, 0);
}

// —— 悬停卡片状态机 ——

function expandCard() {
  if (cardOpen || dialogOpen || current === 'default' || !active) return;
  cardOpen = true;
  clearTimeout(collapseTimer);
  collapsed.hidden = true;
  cardEl.hidden = false;
  // 看过卡片即清除未读标记。
  if (unread.size) {
    unread.clear();
    active?.update?.(rows, ctx);
  }
  renderCard(cardEl, rows, ctx);
  const width = Math.max(280, Math.ceil(Math.max(cardEl.offsetWidth, cardEl.scrollWidth)) + 2);
  const height = Math.ceil(Math.max(cardEl.offsetHeight, cardEl.scrollHeight)) + 2;
  invoke('set_panel', { panel: 'card', size: [width, height] }).catch((failure) => {
    console.warn('set_panel card', failure);
  });
}

function collapseCard(immediate = false) {
  if (!cardOpen) return;
  clearTimeout(collapseTimer);
  cardOpen = false;
  cardEl.hidden = true;
  collapsed.hidden = false;
  // 对话框已接管窗口尺寸（或窗口被隐藏）时只复位显示；
  // 否则经面板机制恢复收起态几何。
  if (!immediate && !dialogOpen) {
    invoke('set_panel', { panel: 'quotes' }).catch((failure) => {
      console.warn('set_panel quotes', failure);
    });
  }
}

root.addEventListener('mouseenter', () => {
  clearTimeout(collapseTimer);
  expandCard();
});
root.addEventListener('mouseleave', () => {
  if (!cardOpen) return;
  clearTimeout(collapseTimer);
  collapseTimer = setTimeout(() => collapseCard(), 220);
});

// 对话框开/关与卡片互斥：打开时立即收起（窗口尺寸由对话框接管），
// 关闭后卡片复位到收起态。
window.addEventListener('tick-panel-change', () => {
  const wasOpen = dialogOpen;
  dialogOpen = Boolean(document.querySelector('dialog[open]'));
  if (cardOpen && dialogOpen !== wasOpen) collapseCard(true);
  declareSize();
});

// 老板键隐藏窗口时把卡片复位；恢复显示时刷新快照。
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') collapseCard(true);
  else refreshSnapshot();
});

// —— 报价、提醒与模式事件 ——

function applyRows(next) {
  rows = next;
  active?.update?.(rows, ctx);
  if (cardOpen) renderCard(cardEl, rows, ctx);
  declareSize();
}

window.addEventListener('tick-quotes', (event) => {
  applyRows(Array.isArray(event.detail) ? event.detail : []);
});

// 初始兜底：tick-quotes 的首帧广播可能早于本模块注册监听；
// 窗口恢复可见时也拉一次快照（隐藏期间后端暂停下发）。
async function refreshSnapshot() {
  try {
    const snapshot = await invoke('quote_snapshot');
    if (Array.isArray(snapshot)) applyRows(snapshot);
  } catch (failure) {
    console.warn('quote_snapshot', failure);
  }
}
refreshSnapshot();

window.__TAURI__.event.listen('alerts-changed', async () => {
  try {
    const history = await invoke('alert_history');
    if (history[0]) unread.add(history[0].pair.symbol);
    active?.update?.(rows, ctx);
    if (cardOpen) renderCard(cardEl, rows, ctx);
    pulseCollapsed();
  } catch (failure) {
    console.warn('alert_history', failure);
  }
});

// 静默提醒的可见提示：收起态微闪两次，不弹出任何东西。
function pulseCollapsed() {
  const el = root.querySelector('.pres');
  if (!el) return;
  el.classList.remove('pres-alerting');
  void el.offsetWidth; // 重置进行中的动画
  el.classList.add('pres-alerting');
  el.addEventListener(
    'animationend',
    () => el.classList.remove('pres-alerting'),
    { once: true },
  );
}

function paintModeButtons(id) {
  for (const button of document.querySelectorAll('.presentation-modes [data-presentation]')) {
    button.setAttribute('aria-pressed', String(button.dataset.presentation === id));
  }
}

async function setMode(id) {
  if (!(id in MODE_LOADERS) && id !== 'default') id = 'default';
  // 模式切换（含重复选择当前模式）会重置面板栈：同步关闭设置对话框，
  // 否则 main 因对话框打开而隐藏，用户只能看到空窗口。
  const settingsDialog = document.querySelector('#settings-dialog');
  if (settingsDialog?.open) settingsDialog.close();
  if (id === current && (id === 'default' || active)) return;
  collapseCard(true);
  active?.unmount?.(collapsed);
  active = null;
  signature = '';
  collapsed.replaceChildren();
  current = id;
  document.documentElement.dataset.presentation = id;
  paintModeButtons(id);
  if (id === 'default') {
    root.hidden = true;
    return;
  }
  root.hidden = false;
  try {
    active = (await MODE_LOADERS[id]()).default;
  } catch (failure) {
    console.error('加载展示模式失败', failure);
    document.documentElement.dataset.presentation = 'default';
    current = 'default';
    root.hidden = true;
    return;
  }
  collapsed.replaceChildren();
  active.mount?.(collapsed, ctx);
  active.update?.(rows, ctx);
  declareSize();
  refreshSnapshot();
}

for (const button of document.querySelectorAll('.presentation-modes [data-presentation]')) {
  button.addEventListener('click', async () => {
    const id = button.dataset.presentation;
    try {
      await invoke('set_presentation', { presentation: id });
      error.textContent = '';
    } catch (failure) {
      error.textContent = String(failure);
    }
  });
}

window.__TAURI__.event.listen('presentation-changed', ({ payload }) => setMode(payload));

invoke('display_prefs')
  .then((prefs) => setMode(prefs.presentation ?? 'default'))
  .catch((failure) => {
    console.warn('display_prefs', failure);
  });
