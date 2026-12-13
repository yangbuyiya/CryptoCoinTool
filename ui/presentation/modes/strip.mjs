// 隐身条模式：全部自选并排显示无千分位价格；每个数字下方的短线
// 表示涨跌（颜色区分方向、长度表示幅度）；滚轮或单击切换价格/涨跌幅。
import { h } from '../dom.mjs';

const DISPLAY_KEY = 'tick-strip-display';
let view = null;
let rows = [];
let display = 'price';

function readDisplay(ctx) {
  const saved = ctx.recall(DISPLAY_KEY);
  display = saved === 'change' ? 'change' : 'price';
}

/** 涨跌短线长度：|涨跌幅| 每 5% 拉满，最少 16%。可被 node:test 导入。 */
export function ampOf(change) {
  const value = Math.abs(Number.parseFloat(change));
  return (Number.isFinite(value) ? Math.min(1, Math.max(0.16, value / 5)) : 0.16).toFixed(2);
}

function cell(row, ctx) {
  const unread = ctx.unread.has(row.symbol);
  const stale = row.stale ? ' stale' : '';
  const attrs = {
    class: `pres-cell${row.negative ? ' dn' : ''}${stale}${unread ? ' unread' : ''}`,
    style: `--amp:${ampOf(row.change)}`,
  };
  if (display === 'change') {
    return h(
      'span',
      attrs,
      (row.change ?? '—').replace('%', ''),
      h('i', { class: 'pres-frac' }, '%'),
    );
  }
  const plain = (row.price ?? '—').replace(/,/g, '');
  const dot = plain.indexOf('.');
  const whole = dot < 0 ? plain : plain.slice(0, dot);
  const frac = dot < 0 ? '' : plain.slice(dot + 1);
  return h(
    'span',
    attrs,
    whole,
    frac ? h('span', null, '.', h('i', { class: 'pres-frac' }, frac)) : null,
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

function toggleMetric(ctx) {
  display = display === 'price' ? 'change' : 'price';
  ctx.remember(DISPLAY_KEY, display);
  paint(ctx);
}

export default {
  id: 'strip',
  limit: 0,
  mount(el, ctx) {
    readDisplay(ctx);
    view = h('div', { class: 'pres strip', 'data-tauri-drag-region': '' });
    el.append(view);
    view.addEventListener('click', () => toggleMetric(ctx));
    view.addEventListener(
      'wheel',
      (event) => {
        event.preventDefault();
        toggleMetric(ctx);
      },
      { passive: false },
    );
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
