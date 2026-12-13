// 悬停卡片：全部自选、走势线、点击进详情、空态入口。
import { h } from './dom.mjs';
import { sparkPath, sparkTone } from './sparkline.mjs';

export function renderCard(el, rows, ctx) {
  const body = rows.length
    ? rows.map((row) => cardRow(row, ctx))
    : [
        h(
          'button',
          { class: 'pres-add', type: 'button', onclick: () => ctx.openManage() },
          '＋ 添加币种',
        ),
      ];
  el.replaceChildren(
    h('div', { class: 'card-head', 'data-tauri-drag-region': '' }, '自选行情'),
    ...body,
    h(
      'div',
      { class: 'card-foot' },
      h('button', { type: 'button', onclick: () => ctx.toggleTheme() }, '主题'),
      h('button', { type: 'button', onclick: () => ctx.openAlerts() }, '提醒'),
      h('button', { type: 'button', onclick: () => ctx.openSettings() }, '设置'),
    ),
  );
}

function cardRow(row, ctx) {
  const spark = row.spark?.length > 1
    ? h(
        'svg',
        {
          class: `spark ${sparkTone(row.spark)}`,
          viewBox: '0 0 64 16',
          'aria-hidden': 'true',
        },
        h('path', { d: sparkPath(row.spark, 64, 16) }),
      )
    : null;
  return h(
    'div',
    { class: 'card-row', onclick: () => ctx.openPair(row.symbol, row.base) },
    h('i', { class: 'pres-unread', hidden: !ctx.unread.has(row.symbol) }),
    h('span', { class: 'pres-base' }, row.base),
    spark,
    h(
      'span',
      { class: `pres-price${row.stale ? ' stale' : ''}` },
      row.price ?? '—',
    ),
    h(
      'span',
      { class: `pres-change ${row.negative ? 'down' : 'up'}${row.stale ? ' stale' : ''}` },
      row.change ?? '',
    ),
  );
}
