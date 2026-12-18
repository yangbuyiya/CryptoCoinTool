import { groupItems } from './model.mjs';

function element(type, name, parent) {
  const node = document.createElement(type);
  node.className = name;
  parent.append(node);
  return node;
}

// 不触碰公共 SVG、读数或坐标范围。隐去时一并销毁明细、焦点和命中区域。
export function createPainter(root) {
  const slot = document.getElementById('chart-account-slot');
  const button = element('button', 'account-chart-button', slot);
  const note = element('span', 'account-chart-note', slot);
  note.setAttribute('role', 'status');
  const layer = element('div', 'account-chart-layer', root);
  const positions = element('div', 'account-chart-positions', root);
  const card = element('section', 'account-chart-card', root);
  const title = element('header', '', card);
  const heading = element('b', '', title);
  const close = element('button', 'text-button', title);
  close.textContent = '收起';
  const list = element('div', 'account-chart-list', card);
  element('small', '', card).textContent = '仅供核对，穿线不代表成交。触发依据以委托为准。';
  button.textContent = '账户';
  button.setAttribute('aria-expanded', 'false');
  card.hidden = true;
  function dismiss(focus = true) {
    if (card.hidden) return false;
    card.hidden = true;
    button.setAttribute('aria-expanded', 'false');
    list.replaceChildren();
    heading.textContent = '';
    if (focus) button.focus();
    return true;
  }
  let items = [], name = '';
  function details() {
    heading.textContent = name + ' · 只读';
    while (list.children.length > items.length) list.lastChild.remove();
    for (const [index, item] of items.entries()) {
      const row = list.children[index] || element('div', '', list);
      row.dataset.tone = item.tone;
      if (row.textContent !== item.text) row.textContent = item.text;
    }
  }
  function show(item) {
    if (!items.length) return;
    card.hidden = false;
    button.setAttribute('aria-expanded', 'true');
    details();
    if (item) list.children[items.indexOf(item)]?.scrollIntoView({ block: 'nearest' });
    close.focus({ preventScroll: true });
  }
  button.onclick = () => { if (!dismiss()) show(); };
  close.onclick = () => dismiss();
  document.addEventListener('pointerdown', e => {
    if (!card.contains(e.target) && !layer.contains(e.target) && !positions.contains(e.target) && !slot.contains(e.target)) dismiss(false);
  });

  function reset() {
    dismiss(false);
    items = [];
    name = '';
    note.textContent = '';
    layer.replaceChildren();
    positions.replaceChildren();
    button.textContent = '账户';
    button.disabled = true;
    slot.hidden = true;
  }
  reset();
  function paint(geom, instrument, next, state) {
    if (!geom) return reset();
    name = instrument;
    items = next;
    slot.hidden = false;
    button.textContent = '账户' + (items.length ? ' ' + items.length : '');
    button.disabled = !items.length;
    note.textContent = state;
    if (!items.length) dismiss(false);
    else if (!card.hidden) details();

    // 复用相同位置的原生控件，标记价频繁变化也不打断点按、焦点或明细滚动。
    let used = 0, badges = 0;
    function take(tag) {
      const node = layer.children[used++];
      if (node?.localName === tag) return node;
      const replacement = element(tag, '', layer);
      if (node) node.replaceWith(replacement);
      return replacement;
    }
    for (const item of items) {
      if (!item.position || (item.price && item.price >= geom.low && item.price <= geom.high)) continue;
      const badge = positions.children[badges++] || element('button', '', positions);
      badge.textContent = item.short;
      badge.dataset.tone = item.tone;
      badge.onclick = () => show(item);
    }
    while (positions.children.length > badges) positions.lastChild.remove();
    const edge = geom.right - geom.reserve;
    const left = Math.min(edge * .48, Math.max(174, edge * .36));
    for (const group of groupItems(items, geom)) {
      for (const item of group.items) {
        const line = take('i');
        line.dataset.tone = item.tone;
        line.style.top = geom.y(item.price) + 'px';
        line.style.left = left + 'px';
        line.style.width = Math.max(0, edge - left) + 'px';
      }
      const [first] = group.items;
      const tag = take('button');
      tag.dataset.tone = first.tone;
      tag.style.left = left + 'px';
      tag.style.maxWidth = Math.max(60, edge - left - 8) + 'px';
      tag.style.top = (group.at - 10) + 'px';
      tag.textContent = (group.items.length > 1 ? group.items.length + ' 笔 · ' : '') + first.short;
      tag.onclick = () => show(first);
    }
    while (layer.children.length > used) layer.lastChild.remove();
  }
  return { paint, reset, dismiss };
}
