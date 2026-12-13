import test from 'node:test';
import assert from 'node:assert/strict';
import { sparkPath, sparkTone } from '../../ui/presentation/sparkline.mjs';
import { ampOf } from '../../ui/presentation/modes/strip.mjs';
import { sparkPoints } from '../../ui/presentation/modes/trace.mjs';

test('sparkline covers the full box and normalizes any range', () => {
  const path = sparkPath([10, 12, 11, 30], 64, 16);
  const points = path.replace(/^M/, '').split(' L');
  assert.equal(points.length, 4);
  for (const point of points) {
    const [x, y] = point.split(',').map(Number);
    assert.ok(x >= 0 && x <= 64, `x 越界：${x}`);
    assert.ok(y >= 2 && y <= 14, `y 应留出 padding：${y}`);
  }
  // 恒定序列也能画出一条线（span 为 0 时退化为中位高度）。
  const flat = sparkPath([5, 5, 5], 60, 12);
  assert.match(flat, /^M[\d.]+,[\d.]+ L/);
  assert.equal(sparkPath([1], 64, 16), '');
  assert.equal(sparkPath(null, 64, 16), '');
});

test('sparkline tone follows first vs last', () => {
  assert.equal(sparkTone([1, 2, 3]), 'up');
  assert.equal(sparkTone([3, 2, 1]), 'down');
  assert.equal(sparkTone([3, 1, 3]), 'flat');
  assert.equal(sparkTone([]), 'flat');
});

test('strip underline amplitude grows with the change and clamps', () => {
  assert.equal(ampOf('+0.50%'), '0.16', '小幅最少 16%');
  assert.equal(ampOf('-2.50%'), '0.50', '每 5% 拉满');
  assert.equal(ampOf('+9.99%'), '1.00', '最多 100%');
  assert.equal(ampOf('—'), '0.16', '无数据也有一条最短线');
});

test('trace spark points span the box and end at the last value', () => {
  const { points, endY } = sparkPoints([10, 20], 40, 13);
  assert.equal(points, '0.0,11.5 40.0,1.5', '上涨收在高位');
  assert.equal(endY, 1.5);
  const flat = sparkPoints([5, 5, 5], 40, 13);
  assert.equal(flat.points, '0.0,11.5 20.0,11.5 40.0,11.5', '恒定序列贴住下沿');
  assert.equal(flat.endY, 11.5);
  const fallback = sparkPoints([], 40, 13);
  assert.equal(fallback.points, '0,6.5 40,6.5', '无数据画一条平线');
});
