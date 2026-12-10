import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { sample } from '../fixtures/trend-samples.mjs';
import { analyzeHourly } from '../../ui/generated/trend-engine.mjs';

const expected = JSON.parse(readFileSync(new URL('../fixtures/trend-expected.json', import.meta.url)));
for (const entry of expected) {
  test('pinned upstream forecast · ' + entry.case, () => {
    const {symbol, closedAtMs, candles} = sample(...entry.args);
    const {forecast, higherCloseMs} = analyzeHourly(symbol, candles, closedAtMs);
    const {direction, status, reasonCodes, long, short, support, resistance, timeframeAssessment} = forecast;
    assert.deepEqual({direction, status, reasonCodes, long, short, support, resistance, timeframeAssessment, higherCloseMs}, entry.expected);
    assert.ok(higherCloseMs === null || higherCloseMs === Date.UTC(2026, 0, 5, 8));
  });
}
