import { requestChart } from './access.mjs';
import { chartAccess } from './model.mjs';
import { createPainter } from './painter.mjs';
import { observeAccountSettings } from './settings.mjs';
import { createSubscriber } from './subscriber.mjs';

export function createAccountOverlay({ root, redraw }) {
  const css = document.createElement('link');
  css.rel = 'stylesheet';
  css.href = new URL('./layer.css', import.meta.url).href;
  document.head.append(css);

  const painter = createPainter(root);
  let prefs, key, geometry, paint;

  function hide() {
    if (key) requestChart(undefined);
    key = geometry = paint = undefined;
    painter.reset();
  }
  observeAccountSettings(value => {
    if (key) hide();
    prefs = value;
    if (prefs?.enabled) queueMicrotask(redraw);
  });

  function draw({ view, geom, history }) {
    const access = geom && chartAccess(view, history, prefs);
    if (!access) {
      if (key) hide();
      return;
    }
    geometry = geom;
    if (access.key === key) return paint?.();
    key = access.key;
    paint = undefined;
    painter.reset();
    requestChart(createSubscriber(access, window.__TAURI__.core, (items, status) => {
      if (key !== access.key) return;
      if (!items) {
        paint = undefined;
        return painter.reset();
      }
      paint = () => painter.paint(geometry, access.instrument, items, status);
      paint();
    }));
  }
  return { draw, hide, dismiss: painter.dismiss };
}
