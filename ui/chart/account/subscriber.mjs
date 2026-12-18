import { createAccountFeed } from '../../account-controller.mjs';
import { chartItems } from './model.mjs';

// 各分类独立续期。完整快照缺失时只移除该类标记，过期心跳不能重新揭示旧数据。
export function createSubscriber(access, native, render, clock = globalThis) {
  const feeds = [], pages = new Map();
  let epoch = 0, channel;

  function emit() {
    const current = [...pages.values()];
    const stale = current.some(page => page.state === 'stale');
    const partial = current.length !== access.pages.length || current.some(page => !page.ready);
    const fallback = current.some(page => page.state !== 'live');
    const items = current.flatMap(page => page.items);
    const status = stale ? '部分非最新，已隐藏' : partial ? '校准中' : fallback ? '快照' : items.length ? '' : '暂无记录';
    render(items, status);
  }
  function stop() {
    epoch++;
    if (channel) channel.onmessage = () => {};
    channel = undefined;
    for (const feed of feeds) feed.stop();
    feeds.length = 0;
    pages.clear();
    render();
  }
  function error(message) {
    stop();
    render([], message);
  }
  function start(token) {
    stop();
    const ticket = epoch;
    const receivers = new Map();
    channel = new native.Channel();
    channel.onmessage = ({ page, update }) => {
      if (ticket === epoch) receivers.get(page)?.(update);
    };
    for (const name of access.pages) {
      const feed = createAccountFeed({
        clock,
        subscribe(page, receive) { receivers.set(page, receive); },
        requestRefresh: () => native.invoke('account_refresh'),
        onClosed() { if (ticket === epoch) error('账户连接已失效'); },
        render(page) {
          if (ticket !== epoch) return;
          if (page.state === 'stale') page.rows = null;
          pages.set(name, { state: page.state, ready: !!page.rows, items: chartItems(name, page.rows || []) });
          emit();
        },
      });
      feeds.push(feed);
      feed.start(name);
    }
    native.invoke('account_chart_stream', {
      token, owner: access.owner, instrument: access.instrument, onUpdate: channel,
    }).catch(() => { if (ticket === epoch) error('无法读取账户图层'); });
  }
  return { start, stop, error };
}
