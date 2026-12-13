// 痕迹模式：全部自选并排显示最近 48 个价格点的微缩走势线，
// 只有方向没有数字，单色无红绿；未读币种的端点亮起暖色。
import { h } from '../dom.mjs';

const WIDTH = 40;
const HEIGHT = 13;
const PAD = 1.5;
let view = null;
let rows = [];

/** 48 点压成 polyline 坐标串与端点 y；数据不足时退化为平线。
 * 纯函数，可被 node:test 导入。 */
export function sparkPoints(values, width = WIDTH, height = HEIGHT, pad = PAD) {
  if (!Array.isArray(values) || values.length < 2) {
    return { points: `0,${height / 2} ${width},${height / 2}`, endY: height / 2 };
  }
  const min = Math.min(...values);
  const span = Math.max(...values) - min || 1;
  const points = values
    .map((value, i) =>
      [
        ((i / (values.length - 1)) * width).toFixed(1),
        (pad + (1 - (value - min) / span) * (height - pad * 2)).toFixed(1),
      ].join(','),
    )
    .join(' ');
  const last = values[values.length - 1];
  return { points, endY: pad + (1 - (last - min) / span) * (height - pad * 2) };
}

function cell(row, ctx) {
  const { points, endY } = sparkPoints(row.spark);
  return h(
    'svg',
    {
      class: `pres-spark${row.stale ? ' stale' : ''}${
        ctx.unread.has(row.symbol) ? ' unread' : ''
      }`,
      viewBox: `0 0 ${WIDTH} ${HEIGHT}`,
      'aria-hidden': 'true',
    },
    h('polyline', { points }),
    h('circle', { cx: WIDTH, cy: endY.toFixed(1), r: 1.6 }),
  );
}

function paint(ctx) {
  if (!view) return;
  view.replaceChildren(
    ...(rows.length
      ? rows.map((row) => cell(row, ctx))
      : [
          h(
            'button',
            { class: 'pres-add', type: 'button', onclick: () => ctx.openManage() },
            '＋ 添加币种',
          ),
        ]),
  );
}

export default {
  id: 'trace',
  limit: 0,
  mount(el) {
    view = h('div', { class: 'pres trace', 'data-tauri-drag-region': '' });
    el.append(view);
  },
  update(next, ctx) {
    rows = next;
    paint(ctx);
  },
  unmount(el) {
    view = null;
    rows = [];
    el.replaceChildren();
  },
};
