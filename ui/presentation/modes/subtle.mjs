// 低调模式：单行紧凑看板，最多显示 3 个币种（币种名 + 价格 + 涨跌幅）。
import { h } from '../dom.mjs';
import { exchangeName, showSources } from '../../exchange.mjs';

let view = null;
let signature = '';

function changeClass(row) {
  return `pres-change ${row.negative ? 'down' : 'up'}${row.stale ? ' stale' : ''}`;
}

export default {
  id: 'subtle',
  limit: 3,
  mount(el) {
    view = h('div', { class: 'pres subtle', 'data-tauri-drag-region': '' });
    el.append(view);
  },
  update(rows, ctx) {
    if (!view) return;
    const shown = rows.slice(0, this.limit);
    const extra = rows.length - shown.length;
    const next = rows
      .map(
        (row) =>
          `${row.symbol}:${row.price}:${row.change}:${row.stale}:${ctx.unread.has(row.symbol)}`,
      )
      .join('|') + `#${extra}`;
    if (next === signature) return;
    signature = next;
    const withSources = showSources(rows);
    // replaceChildren 会把 null 参数插成 "null" 文本，先过滤。
    const children = [
      ...shown.map((row) =>
        h(
          'div',
          { class: 'pres-row' },
          h('i', { class: 'pres-unread', hidden: !ctx.unread.has(row.symbol) }),
          h('span', { class: 'pres-base' }, row.base),
          withSources && h('small', { class: 'pres-source' }, exchangeName(row)),
          h(
            'span',
            { class: `pres-price${row.stale ? ' stale' : ''}` },
            row.price ?? '—',
          ),
          h('span', { class: changeClass(row) }, row.change ?? ''),
        ),
      ),
      extra > 0 ? h('div', { class: 'pres-more' }, `+${extra}`) : null,
      rows.length
        ? null
        : h(
            'button',
            { class: 'pres-add', type: 'button', onclick: () => ctx.openManage() },
            '＋ 添加币种',
          ),
    ];
    view.replaceChildren(...children.filter(Boolean));
  },
  unmount(el) {
    view = null;
    signature = '';
    el.replaceChildren();
  },
};
