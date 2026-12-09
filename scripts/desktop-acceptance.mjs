import { access, mkdtemp, readFile, writeFile } from 'node:fs/promises'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const [mode, application, savedProfile] = process.argv.slice(2)
if (!['simulated', 'live'].includes(mode) || !application) {
  console.error('用法：node scripts/desktop-acceptance.mjs <simulated|live> <调试安装版 .app 或 .exe> [测试目录]')
  process.exit(2)
}

const executable = application.endsWith('.app')
  ? join(resolve(application), 'Contents', 'MacOS', 'crypto-coin-tool')
  : resolve(application)
await access(executable)

const profile = savedProfile ? resolve(savedProfile) : await mkdtemp(join(tmpdir(), 'crypto-coin-tool-qa-'))
const marker = join(profile, 'acceptance-mode')
const settings = join(profile, 'settings.json')

if (savedProfile) {
  const originalMode = await readFile(marker, 'utf8')
  if (originalMode !== mode) throw new Error('请使用本脚本为同一模式创建的测试目录。')
  await access(settings)
} else {
  const watchlist = ['BTC', 'ETH', 'SOL'].map((base) => ({
    exchange: 'binance', symbol: `${base}USDT`, base, quote: 'USDT',
  }))
  const rules = mode === 'simulated'
    ? [{ id: 1, pair: watchlist[1], kind: 'buy', target: '3000', status: 'enabled' }]
    : []
  await writeFile(settings, JSON.stringify({
    version: 1, watchlist, rules, history: [], nextRuleId: rules.length + 1,
    window: { position: null, alwaysOnTop: false, opacity: 100 },
  }), { flag: 'wx' })
  await writeFile(marker, mode, { flag: 'wx' })
}

const env = { ...process.env, CRYPTO_COIN_TOOL_ACCEPTANCE: '1', CRYPTO_COIN_TOOL_TEST_CONFIG: settings }
delete env.CRYPTO_COIN_TOOL_DEMO
if (mode === 'simulated') env.CRYPTO_COIN_TOOL_DEMO = '1'

console.log(`测试目录 ${profile}`)
const app = spawn(executable, [], { env, stdio: 'inherit' })
app.once('spawn', () => console.log(`测试应用 PID ${app.pid}`))
app.once('error', (error) => {
  console.error(error.message)
  process.exitCode = 1
})
app.once('exit', (code, signal) => {
  process.exitCode = code ?? (signal ? 1 : 0)
})
