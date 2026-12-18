import { accountTarget, createAccountFeed, selectPosition } from './account-controller.mjs';
import { renderRows, renderSummary, updateTime } from './account-rows.mjs';
import { renderQuotePositions } from './account-quotes.mjs';
import { attachChartSubscriber, chartSubscriber } from './chart/account/access.mjs';
import { installAccountSettings } from './chart/account/settings.mjs';

const { invoke, Channel } = window.__TAURI__.core;
const byId = id => document.getElementById(id);
const dialog = byId('account-dialog');
const form = byId('account-form');
const statusLine = byId('account-status');
const accountError = byId('account-error');
const summary = byId('account-summary');
const summaryOpen = byId('summary-open');
const summarySwitch = byId('summary-switch');
const watchlist = byId('watchlist');
const tabs = [...dialog.querySelectorAll('[data-account-page]')];
const list = byId('account-list');
const notice = byId('account-notice');
const stream = byId('account-stream');
const fresh = byId('account-fresh');
const refresh = byId('account-refresh');
const emptyText = { positions: '暂无合约持仓', orders: '暂无合约委托', algos: '暂无上述类型的策略委托' };

let requested = 'positions';
let view = '';
let version = 0;
let transition = Promise.resolve();
let concealed = false;
let triedRestore = false;
let selected, locate;
let summaryRows, displayedRows, channel;
let warning = '';
let token, chart;

function errorMessage(failure) {
  // 原生命令只返回预先定义的提示，忽略 IPC、序列化等异常的详细信息。
  return typeof failure === 'string' && /^(?:[\u4e00-\u9fff]|OKX )/.test(failure)
    ? failure : '账户暂时不可用，请重试';
}

function clearPrivateContent() {
  chart?.stop();
  feed.stop();
  if (channel) channel.onmessage = () => {};
  channel = undefined;
  summaryRows = displayedRows = undefined;
  renderQuotePositions(watchlist);
  summary.hidden = summarySwitch.hidden = true;
  summaryOpen.replaceChildren();
  delete summary.dataset.state;
  delete summary.dataset.estimated;
  byId('summary-index').textContent = '';
  form.reset();
  form.hidden = true;
  byId('account-retry').hidden = byId('account-settings').hidden = true;
  byId('account-data').hidden = byId('account-monitor').hidden = true;
  byId('account-back').hidden = byId('account-manage').hidden = true;
  byId('account-restore').hidden = byId('account-disconnect').hidden = true;
  byId('account-access').textContent = byId('account-help').textContent = '';
  statusLine.textContent = stream.textContent = fresh.textContent = warning = '';
  delete stream.dataset.state;
  statusLine.removeAttribute('data-connected');
  notice.textContent = accountError.textContent = '';
  list.replaceChildren();
}

function summaryMessage(text, problem = false) {
  summaryRows = undefined;
  renderQuotePositions(watchlist);
  summarySwitch.hidden = true;
  byId('summary-index').textContent = '';
  summaryOpen.toggleAttribute('data-warning', problem);
  summaryOpen.textContent = text;
  summary.hidden = false;
}

function showPosition(delta = 0) {
  if (!summaryRows) return;
  const { row, index } = selectPosition(summaryRows, selected, delta);
  selected = row?.key;
  if (!row) return summaryMessage((summary.dataset.state === 'live' ? '' : '快照 · ') + emptyText.positions);
  summaryOpen.removeAttribute('data-warning');
  renderSummary(summaryOpen, row, summary.dataset.state, summary.hasAttribute('data-estimated'));
  summarySwitch.hidden = summaryRows.length < 2;
  const counter = index + '/' + summaryRows.length;
  if (byId('summary-index').textContent !== counter) byId('summary-index').textContent = counter;
  summary.hidden = false;
}

// 自选数据与账户独立加载。仅在列表行重建时补上已收到的持仓，忽略现货价格跳动。
function updateWatchlist() {
  if (summaryRows) {
    renderQuotePositions(watchlist, summaryRows, summary.hasAttribute('data-estimated'), summary.dataset.state);
  }
}
new MutationObserver(updateWatchlist).observe(watchlist, { childList: true });

function renderFeed({ name, rows, busy, stamp, state, error, estimated }) {
  if (view !== name) return;
  const stale = state === 'stale';
  if (name === 'summary') {
    summary.dataset.state = state;
    summary.toggleAttribute('data-estimated', Boolean(estimated));
    if (stale) {
      const when = stamp == null ? '点击查看并重试' : '上次更新 ' + updateTime(stamp);
      return summaryMessage('持仓非最新 · ' + when, true);
    }
    if (!rows) return summaryMessage('正在读取 OKX 持仓…');
    summaryRows = rows;
    if (rows.length) updateWatchlist();
    return showPosition();
  }

  const label = { connecting: rows ? '初始快照' : '连接中', live: '实时', fallback: '快照', stale: '重连中' }[state];
  if (stream.textContent !== label) stream.textContent = label;
  stream.dataset.state = state;
  if (refresh.disabled !== busy) refresh.disabled = busy;
  const action = busy ? '刷新中…' : stale ? '重试' : '刷新';
  if (refresh.textContent !== action) refresh.textContent = action;
  fresh.toggleAttribute('data-stale', stale);
  const timestamp = stamp == null ? (stale ? '非最新' : '') : (stale ? '非最新 · ' : '更新于 ') + updateTime(stamp);
  if (fresh.textContent !== timestamp) fresh.textContent = timestamp;
  const message = [warning, error || (state === 'fallback' && '实时连接中断，暂用快照')].filter(Boolean).join(' · ');
  if (accountError.textContent !== message) accountError.textContent = message;
  if (!rows || (!rows.length && stale)) {
    notice.textContent = stale ? '暂时无法确认，请重试' : '正在读取…';
  } else if (rows !== displayedRows) {
    const missing = renderRows(list, name, rows, locate, estimated);
    locate = undefined;
    displayedRows = rows;
    notice.textContent = [missing && '原持仓已不在列表中', !rows.length && emptyText[name]].filter(Boolean).join(' · ');
  }
}

const feed = createAccountFeed({
  render: renderFeed,
  subscribe(page, receive) {
    channel = new Channel();
    channel.onmessage = receive;
    return invoke('account_stream', { page, token, onUpdate: channel });
  },
  requestRefresh: () => invoke('account_refresh'),
  async onClosed(failure) {
    const ticket = version;
    clearPrivateContent();
    const status = await invoke('account_status').catch(() => null);
    if (ticket !== version) return;
    if (!status || status.connected) {
      showUnavailable(errorMessage(failure));
    } else {
      triedRestore = true;
      showStatus(status, errorMessage(failure));
    }
  },
});

function showManagement({ connected, remembered, pendingDelete }) {
  const canEnter = !connected && !remembered && !pendingDelete;
  byId('account-settings').hidden = false;
  byId('account-back').hidden = !connected;
  byId('account-restore').hidden = connected || !remembered || pendingDelete;
  byId('account-disconnect').hidden = canEnter;
  byId('account-disconnect').textContent = pendingDelete ? '重试删除本机凭据' : '断开并忘记';
  form.hidden = !canEnter;
  const access = byId('account-access');
  const help = byId('account-help');
  if (pendingDelete) {
    access.textContent = '本机凭据尚未删除';
    help.textContent = '当前账户已断开。请解锁系统凭据库后重试删除，再连接新的账户。';
  } else if (connected || remembered) {
    access.textContent = connected ? 'OKX 实盘 · 只读' : '已保存的 OKX 账户需要重新验证';
    help.textContent = (remembered ? '已在本机记住。' : '仅本次运行有效。') +
      '切换账户前请先断开。断开后将清除本应用保存的本机凭据，交易所的 API Key 仍有效。';
  } else {
    access.textContent = '连接 OKX 实盘账户';
    help.textContent = '请创建仅勾选「读取」的 API Key。连接后可查看永续和交割合约的持仓与委托。';
  }
}

function showStatus(status, message = '') {
  const { connected, remembered, pendingDelete } = status;
  if (view === 'chart') {
    if (connected) chart.start(token);
    else chart.error(message || '请在 OKX 账户面板连接只读账户');
    return;
  }
  warning = status.warning || '';
  if (!connected) {
    selected = locate = undefined;
    if (view === 'summary') {
      return summaryMessage(message || pendingDelete || remembered
        ? 'OKX 账户需处理 · 点击查看' : '连接 OKX 账户，查看合约持仓　›', Boolean(message || pendingDelete));
    }
  }
  if (view !== 'summary') {
    statusLine.textContent = connected ? '已连接 · 只读' : '未连接';
    statusLine.toggleAttribute('data-connected', connected);
    accountError.textContent = message || warning;
  }
  if (!connected || view === 'manage') return showManagement(status);
  if (view !== 'summary') {
    byId('account-monitor').hidden = byId('account-data').hidden = false;
    byId('account-manage').hidden = false;
    byId('account-scope').hidden = view !== 'algos';
  }
  feed.start(view);
}

function showUnavailable(message) {
  if (view === 'chart') return chart.error(message);
  if (view === 'summary') return summaryMessage('账户暂不可用 · 点击重试', true);
  statusLine.textContent = '';
  accountError.textContent = message || '账户暂不可用，请确认窗口可见后重试。';
  byId('account-retry').hidden = false;
}

async function readStatus(ticket) {
  try {
    const status = await invoke('account_status');
    if (ticket !== version) return;
    if (!status.connected && status.remembered && !status.pendingDelete && !triedRestore) {
      if (view === 'summary') summaryMessage('正在验证 OKX 账户…');
      else statusLine.textContent = '正在验证…';
      try {
        const restored = await invoke('account_restore');
        if (ticket === version) showStatus(restored);
      } catch (failure) {
        if (ticket === version) {
          triedRestore = true;
          showStatus(status, errorMessage(failure));
        }
      }
    } else showStatus(status);
  } catch {
    if (ticket === version) showUnavailable();
  }
}

// 停刷和切换保护需串行。私有请求单独运行，以便隐藏时立即取消并丢弃迟到的结果。
function syncView(force = false) {
  const panel = (document.querySelector('dialog[open][data-active]') || document.querySelector('dialog[open]'))?.dataset.panel;
  const next = accountTarget({
    visible: !concealed && !document.hidden,
    panel, requested, summary: document.body.dataset.showPositionSummary === 'true',
    mode: document.documentElement.dataset.presentation,
    chart: Boolean(chartSubscriber()),
  });
  const nextChart = next === 'chart' ? chartSubscriber() : undefined;
  if (!force && next === view && chart === nextChart) return;
  const previous = view;
  view = next;
  const ticket = ++version;
  clearPrivateContent();
  chart = nextChart;
  if (next !== 'positions') locate = undefined;
  // tickViews 返回小窗时可立即还原摘要按钮的焦点，只在保护就绪后填入账户信息。
  if (next === 'summary') summaryMessage('正在读取 OKX 账户…');
  else if (next && next !== 'chart') statusLine.textContent = '正在读取…';
  for (const tab of tabs) tab.setAttribute('aria-pressed', String(tab.dataset.accountPage === view));
  transition = transition.then(async () => {
    if (previous && token) await invoke('account_stop', { token });
    if (ticket !== version) return;
    await visibilityReady;
    // 快速关闭设置时，先等防截图开关落盘，再让原生窗口读取该偏好。
    if (next) await window.tickWindowSettingsSaved();
    if (ticket !== version) return;
    token = await invoke('account_protect', { enabled: Boolean(next) });
    if (next && ticket === version) readStatus(ticket);
  }).catch(failure => {
    if (next && ticket === version) showUnavailable(errorMessage(failure));
  });
}

function openAccount(page, target) {
  locate = target;
  requested = page;
  window.tickViews.open(dialog);
}

function switchPage(page) {
  requested = page;
  syncView();
}

async function changeAccount(request, disconnect = false) {
  const ticket = ++version;
  const site = byId('account-site').value;
  clearPrivateContent();
  selected = locate = undefined;
  triedRestore = true;
  statusLine.textContent = disconnect ? '正在清除…' : '正在验证…';
  try {
    const status = await request;
    if (ticket !== version) return;
    requested = view = status.connected ? 'positions' : 'manage';
    for (const tab of tabs) tab.setAttribute('aria-pressed', String(tab.dataset.accountPage === view));
    showStatus(status);
  } catch (failure) {
    if (ticket !== version) return;
    const status = await invoke('account_status').catch(() => null);
    if (ticket !== version) return;
    byId('account-site').value = site;
    if (status) showStatus(status, errorMessage(failure));
    else showUnavailable();
  }
}

form.addEventListener('submit', event => {
  event.preventDefault();
  if (form.hidden || !dialog.open) return;
  // 密钥仅作为本次 IPC 参数使用。调用后立即重置表单，不等待验证结果。
  changeAccount(invoke('account_connect', {
    credentials: {
      site: byId('account-site').value,
      apiKey: byId('account-api-key').value,
      secretKey: byId('account-secret-key').value,
      passphrase: byId('account-passphrase').value,
    },
    remember: byId('account-remember').checked,
  }));
});

byId('open-account').addEventListener('click', () => openAccount('positions'));
byId('settings-account').addEventListener('click', () => openAccount('manage'));
summaryOpen.addEventListener('click', () => openAccount('positions', summaryRows ? selected : undefined));
byId('summary-prev').addEventListener('click', () => showPosition(-1));
byId('summary-next').addEventListener('click', () => showPosition(1));
byId('account-manage').addEventListener('click', () => switchPage('manage'));
byId('account-back').addEventListener('click', () => switchPage('positions'));
byId('account-restore').addEventListener('click', () => changeAccount(invoke('account_restore')));
byId('account-disconnect').addEventListener('click', () => changeAccount(invoke('account_disconnect'), true));
byId('account-retry').addEventListener('click', () => syncView(true));
for (const tab of tabs) tab.addEventListener('click', () => switchPage(tab.dataset.accountPage));
refresh.addEventListener('click', feed.refresh);

function hideAccount() {
  if (dialog.open) dialog.close();
  syncView();
}
window.addEventListener('tick-panel-change', () => syncView());
attachChartSubscriber(() => syncView());
installAccountSettings(invoke);
window.addEventListener('tick-summary-change', () => syncView());
document.addEventListener('visibilitychange', () => document.hidden ? hideAccount() : syncView());
const visibilityReady = Promise.all([
  window.__TAURI__.event.listen('account-disconnected', () => {
    if (view === 'chart') chart.error('账户已断开');
  }),
  window.__TAURI__.event.listen('account-conceal', ({ payload }) => {
    concealed = true;
    hideAccount();
    // The native WebView stays masked until the old form and rows have been cleared.
    invoke('account_cleared', { id: payload }).catch(() => {});
  }),
  window.__TAURI__.event.listen('account-resume', () => { concealed = false; syncView(); }),
]);
let mode = document.documentElement.dataset.presentation;
new MutationObserver(() => {
  const next = document.documentElement.dataset.presentation;
  if (mode === next) return;
  mode = next;
  hideAccount();
}).observe(document.documentElement, {
  attributes: true, attributeFilter: ['data-presentation'],
});
syncView();
