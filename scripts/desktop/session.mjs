import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:net';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

export async function until(check, description, timeout = 15000) {
  const deadline = Date.now() + timeout;
  do {
    const value = await check();
    if (value) return value;
    await delay(100);
  } while (Date.now() < deadline);
  throw Error('超时 · ' + description);
}

export async function withDesktop(executable, profile, environment, run) {
  const server = createServer().listen(0, '127.0.0.1');
  await once(server, 'listening');
  const port = server.address().port;
  await new Promise(resolve => server.close(resolve));
  const child = spawn(executable, [], {windowsHide:true, stdio:'ignore', env:{
    ...process.env, ...environment, WEBVIEW2_USER_DATA_FOLDER:join(profile, 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port=' + port,
  }});
  const exited = once(child, 'exit');
  let socket;
  try {
    const target = await until(async () => {
      if (child.exitCode !== null) throw Error('测试进程已退出 ' + child.exitCode);
      try {
        const views = await (await fetch('http://127.0.0.1:' + port + '/json/list')).json();
        return views.find(view => new URL(view.url).hostname === 'tauri.localhost');
      } catch { return null; }
    }, '安装版 WebView2');
    socket = new WebSocket(target.webSocketDebuggerUrl);
    await once(socket, 'open');
    const pending = new Map();
    let sequence = 0;
    socket.onmessage = ({data}) => {
      const reply = JSON.parse(data);
      pending.get(reply.id)?.(reply);
    };
    function command(method, params = {}) {
      return new Promise((resolve, reject) => {
        const id = ++sequence;
        const timeout = setTimeout(() => {pending.delete(id); reject(Error(method + ' 超时'));}, 20000);
        pending.set(id, reply => {
          clearTimeout(timeout); pending.delete(id);
          if (reply.error) reject(Error(reply.error.message));
          else resolve(reply.result);
        });
        socket.send(JSON.stringify({id, method, params}));
      });
    }
    async function evaluate(expression) {
      const reply = await command('Runtime.evaluate', {expression, returnByValue:true, awaitPromise:true});
      if (reply.exceptionDetails) throw Error(reply.exceptionDetails.exception?.description || reply.exceptionDetails.text);
      return reply.result.value;
    }
    const invoke = (name, args={}) => evaluate('window.__TAURI__.core.invoke(' + JSON.stringify(name) + ',' + JSON.stringify(args) + ')');
    async function click(selector) {
      await until(async () => {
        const point = await evaluate(`(() => {
          const el = document.querySelector(${JSON.stringify(selector)});
          if (!el || el.disabled) return null;
          el.scrollIntoView({block:'nearest'});
          const rect = el.getBoundingClientRect(), x = rect.x + rect.width / 2, y = rect.y + rect.height / 2;
          if (!el.contains(document.elementFromPoint(x,y))) return null;
          window.__tickTestClick?.abort();
          const listener = new AbortController();
          window.__tickTestClick = listener; window.__tickTestClicked = false;
          document.addEventListener('click', e => { window.__tickTestClicked = el.contains(e.target); },
            {capture:true, once:true, signal:listener.signal});
          return {x,y};
        })()`);
        if (!point) return false;
        await command('Input.dispatchMouseEvent', {type:'mouseMoved', ...point});
        for (const type of ['mousePressed','mouseReleased']) {
          await command('Input.dispatchMouseEvent',{type,...point,button:'left',clickCount:1});
        }
        return evaluate('window.__tickTestClicked');
      }, selector);
    }
    async function input(selector, value) {
      await click(selector);
      await evaluate('document.querySelector(' + JSON.stringify(selector) + ').select()');
      await command('Input.insertText', {text:String(value)});
    }
    async function startCounts() {
      await command('Profiler.enable');
      await command('Profiler.startPreciseCoverage',{callCount:true, detailed:false});
    }
    let engineName;
    async function counts(chart=false) {
      const {result} = await command('Profiler.takePreciseCoverage');
      const page = result.find(script => script.url.endsWith('/trend-page.mjs'));
      const engine = result.find(script => script.url.endsWith('/generated/trend-engine.mjs'));
      if (engine && !engineName) {
        engineName = await evaluate("import('./generated/trend-engine.mjs').then(m=>m.analyzeHourly.name)");
      }
      const count = (script, name) => script?.functions.find(f => f.functionName === name)?.ranges[0].count ?? 0;
      const counters={requests:count(page,'fetchHistory'), calculations:count(engine,engineName)};
      if (chart) {
        const plot=result.find(script=>script.url.endsWith('/chart-plot.mjs'));
        const controller=result.find(script=>script.url.endsWith('/chart-controller.mjs'));
        counters.draws=count(plot,'draw');
        counters.ticks=count(controller,'tick');
      }
      return counters;
    }
    async function stopCounts() { await command('Profiler.stopPreciseCoverage'); await command('Profiler.disable'); }
    await until(() => evaluate("Boolean(window.tickViews && document.querySelector('#watchlist'))"), '行情小窗');
    try {
      await run({pid:child.pid, exited, evaluate, invoke, click, input, command, startCounts, counts, stopCounts});
    } catch (error) {
      const state = await evaluate("({panels:[...document.querySelectorAll('dialog[open]')].map(d=>d.id),active:document.activeElement?.outerHTML.slice(0,180),visible:document.querySelector('dialog[data-active]')?.innerText})").catch(()=>null);
      console.error('测试窗口状态', state);
      throw error;
    }
    if (child.exitCode === null) {
      // The app may terminate before the exit command's IPC promise resolves.
      await command('Runtime.evaluate', {expression:"void window.__TAURI__.core.invoke('control_window',{action:'exit'})"}).catch(()=>{});
      await until(() => child.exitCode !== null, '退出应用后进程结束');
    }
    assert.equal((await exited)[0], 0);
  } finally {
    socket?.close();
    if (child.exitCode === null && child.signalCode === null) child.kill();
  }
}
