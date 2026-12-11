import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { until, withDesktop } from './session.mjs';
import { windows } from './trend-check.mjs';

const [directory] = process.argv.slice(2);
assert.ok(directory, '请提供隔离安装包目录');
const qa = resolve(directory);
const { identity, binary, port } = JSON.parse(await readFile(join(qa, 'qa.json'), 'utf8'));
assert.match(identity, /^com\.cryptocointool\.oneclickqa[0-9a-f]+$/);
assert.equal(binary, 'tick-one-click-qa');

const exe = join(qa, 'installed', binary + '.exe');
const target = '0.1.4';
const installer = join(qa, target, `Tick One Click QA_${target}_x64-setup.exe`);
const packageBytes = await readFile(installer);
const signature = (await readFile(installer + '.sig', 'utf8')).trim();
const manifest = {
  version: target,
  notes: '隔离测试发布说明',
  platforms: { 'windows-x86_64': { url: `http://127.0.0.1:${port}/setup.exe`, signature } },
};
let mode = 'available';
let downloads = 0;
let completeDownload;
const server = createServer((request, response) => {
  if (request.url === '/latest.json') {
    response.writeHead(mode === 'offline' ? 503 : 200, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify(manifest));
    return;
  }
  assert.equal(request.url, '/setup.exe');
  downloads++;
  response.writeHead(200, { 'Content-Type': 'application/octet-stream' });
  if (mode === 'tampered') {
    response.end('tampered');
  } else {
    response.write(packageBytes.subarray(0, 16384));
    completeDownload = () => response.end(packageBytes.subarray(16384));
  }
});
server.listen(port, '127.0.0.1');
await once(server, 'listening');

const pair = base => ({ exchange: 'binance', base, symbol: base + 'USDT', quote: 'USDT' });
const settings = join(process.env.APPDATA, identity, 'settings.json');
const fixture = {
  version: 2, watchlist: ['BTC', 'ETH'].map(pair),
  rules: [{ id: 1, pair: pair('ETH'), kind: 'buy', comparison: 'atOrBelow', target: '95', status: 'enabled' }],
  history: [], nextRuleId: 2,
  window: { size: [280, 140], position: windows('monitors')[0].position, opacity: 88, alwaysOnTop: false, globalOpacity: false },
};
await mkdir(join(process.env.APPDATA, identity), { recursive: true });
await writeFile(settings, JSON.stringify(fixture));
const saved = async () => JSON.parse(await readFile(settings, 'utf8'));
const env = { CRYPTO_COIN_TOOL_DEMO: '1', CRYPTO_COIN_TOOL_TEST_CONFIG: settings };
const visible = (app, selector) => app.evaluate(`!document.querySelector(${JSON.stringify(selector)}).hidden`);
const text = (app, selector) => app.evaluate(`document.querySelector(${JSON.stringify(selector)}).textContent`);
const status = app => app.invoke('update_status');
const phase = (app, expected) => until(async () => (await status(app)).phase === expected, '更新状态 ' + expected);
const showBanner = app => until(() => visible(app, '#update-banner'), '发现新版');
const activeWindows = () => JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-Command', [
  'if ((Get-Item -LiteralPath $env:TICK_QA_INSTALLED_EXE).VersionInfo.ProductVersion -ne "0.1.4") { "[]"; exit }',
  '$found = @(Get-Process -Name tick-one-click-qa -ErrorAction SilentlyContinue',
  '| Where-Object { $_.Path -eq $env:TICK_QA_INSTALLED_EXE -and $_.MainWindowHandle -ne 0 }',
  '| ForEach-Object { [int]$_.Id }); ConvertTo-Json -InputObject $found -Compress',
].join(' ')], { encoding: 'utf8', windowsHide: true, env: { ...process.env, TICK_QA_INSTALLED_EXE: exe } }));
let restartedPid;
try {
  await withDesktop(exe, qa, env, async app => {
    await showBanner(app);
    assert.match(await text(app, '#update-banner-status'), /0\.1\.3 → 0\.1\.4/);
    await app.click('#view-update-notes');
    await until(() => app.evaluate("document.querySelector('#update-details').open"), '展开说明');
    assert.equal(await text(app, '#update-notes'), manifest.notes);
    await app.click('#settings-dialog [data-close]');
    await app.click('#dismiss-update');
    assert.equal(await visible(app, '#update-banner'), false);
    assert.equal(downloads, 0);

    await app.click('#open-settings');
    mode = 'offline';
    await app.click('#check-update');
    await phase(app, 'checkFailed');
    mode = 'available';
    await app.click('#check-update');
    await phase(app, 'available');
    assert.equal(await visible(app, '#apply-update'), true);
    assert.equal(await visible(app, '#update-banner'), false);
  });

  await withDesktop(exe, qa, env, async app => {
    await showBanner(app);
    mode = 'tampered';
    await app.click('#apply-banner-update');
    await until(async () => (await text(app, '#update-banner-error')).includes('签名验证失败'), '坏签名错误');
    assert.equal(await visible(app, '#banner-update-releases'), true);
    assert.equal(downloads, 1);
    mode = 'available';
    await app.click('#apply-banner-update');
    await until(async () => (await status(app)).received === 16384, '收到一段安装包');
    assert.equal(await app.evaluate("document.querySelector('#update-banner progress').position"), -1);
    await app.invoke('control_window', { action: 'minimize' });
    await until(async () => (await app.invoke('demo_window_state'))[0], '下载中收起');
    await app.invoke('demo_quote', { symbol: 'ETHUSDT', price: '94', change: '-2', stale: false });
    const record = await until(async () => (await app.invoke('alert_history')).find(entry => entry.ruleId === 1), '下载中触发提醒');
    await until(() => windows('notifications', identity).some(entry => entry.launch === `${identity}://record/1/${record.timeMs}`), '下载中显示 Windows 通知');
    await once(spawn(exe, [], { windowsHide: true, stdio: 'ignore', env: { ...process.env, ...env } }), 'exit');
    await until(async () => !(await app.invoke('demo_window_state'))[0], '恢复小窗');
    assert.equal(await visible(app, '#update-banner .update-transfer'), true);
    const beforeInstall = await saved();
    assert.equal(beforeInstall.rules[0].status, 'triggered');
    completeDownload();
    const [exitCode] = await Promise.race([
      app.exited,
      delay(25000, null, { ref: false }).then(() => { throw Error('超时 · 一键更新启动安装器'); }),
    ]);
    assert.equal(exitCode, 0);
    restartedPid = await until(() => {
      const pids = activeWindows();
      return pids.length === 1 && pids[0] !== app.pid && pids[0];
    }, '新版重新打开单实例', 30000);
    assert.deepEqual(await saved(), beforeInstall);
  });
  assert.equal(downloads, 2);
  console.log(JSON.stringify({ target, restartedPid, bytes: packageBytes.length, downloads, settingsPreserved: true }));
} finally {
  server.closeAllConnections();
  await new Promise(resolveClose => server.close(resolveClose));
}
