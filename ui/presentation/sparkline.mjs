// 48 点走势线的 SVG path 纯函数，可被 node:test 直接导入。
export function sparkPath(values, width, height, padding = 2) {
  if (!Array.isArray(values) || values.length < 2) return '';
  if (!(width > 0) || !(height > 0)) return '';
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = max - min || 1;
  const step = width / (values.length - 1);
  const usable = height - padding * 2;
  const points = values.map((value, index) => {
    const x = index * step;
    const y = padding + usable * (1 - (value - min) / span);
    return `${round(x)},${round(y)}`;
  });
  return `M${points.join(' L')}`;
}

export function sparkTone(values) {
  if (!Array.isArray(values) || values.length < 2) return 'flat';
  const first = values[0];
  const last = values.at(-1);
  if (last > first) return 'up';
  if (last < first) return 'down';
  return 'flat';
}

function round(value) {
  return Math.round(value * 100) / 100;
}
