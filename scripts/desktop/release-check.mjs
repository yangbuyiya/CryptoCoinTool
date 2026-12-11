import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, unlink, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { setTimeout as delay } from 'node:timers/promises';
import { withDesktop, until } from './session.mjs';
import { windows } from './trend-check.mjs';
import { analyzeHourly } from '../../ui/generated/trend-engine.mjs';
import { priceText } from '../../ui/trend-view.mjs';

const HOUR = 3_600_000;
const [oldExe, newExe] = process.argv.slice(2);
const chartQA = process.argv.includes('--chart-qa');
assert.ok(oldExe && newExe, '请提供旧版、新版两个隔离安装程序的可执行文件路径');
const bases = ['BTC','ETH','SOL'];
const utc = ms => new Date(ms).toISOString().slice(0,16).replace('T',' ') + ' UTC';
async function binance(path) {
  const response=await fetch('https://data-api.binance.vision/api/v3/'+path,{signal:AbortSignal.timeout(15000)});
  if (!response.ok) throw Error('Binance HTTP '+response.status);
  return response.json();
}
// Visual input and DPI transitions are covered by trend-check. Activate the same DOM
// controls directly here so an asynchronous resize cannot add an extra sample action.
const activate = (app, selector) => app.evaluate('document.querySelector('+JSON.stringify(selector)+').click()');
const closed = app => until(() => app.evaluate("!document.querySelector('dialog[open]') && innerWidth===312 && innerHeight===180"), '回到常驻小窗');
async function verifyPair(app, base) {
  const symbol = base+'USDT';
  await activate(app,'[data-symbol="'+symbol+'"] .quote-row');
  await activate(app,'#trend-tab');
  await until(()=>app.evaluate("Boolean(document.querySelector('#trend-content .trend-time'))"),symbol+' 收盘数据',35000);
  const shown=await app.evaluate(`(() => {
    const root=document.querySelector('#trend-content');
    return {stamp:root.querySelector('.trend-time').textContent,title:root.querySelector('.trend-heading h3').textContent,
      context:root.querySelector('.trend-context').textContent,source:root.querySelector('.trend-heading small').textContent,
      rows:[...root.querySelectorAll(':scope > .trend-plan .trend-level strong')].map(el=>el.textContent),
      labels:[...root.querySelectorAll(':scope > .trend-plan .trend-level span')].map(el=>el.textContent)};
  })()`);
  const {serverTime}=await binance('time');
  const end=Math.floor(serverTime/HOUR)*HOUR;
  assert.equal(shown.stamp,'收盘 '+utc(end));
  assert.ok(shown.context.includes(utc(Math.floor(end/(4*HOUR))*4*HOUR)));
  assert.equal(shown.source,'Binance 现货 · USDT');
  const rows=await binance('klines?'+new URLSearchParams({symbol,interval:'1h',limit:'800',endTime:String(end-1)}));
  assert.equal(rows.length,800);
  assert.equal(rows.at(-1)[6]+1,end);
  const bars=rows.map(([time,open,high,low,close,volume],i)=>{
    assert.equal(time,end-(800-i)*HOUR);
    return {time:time/1000,open:+open,high:+high,low:+low,close:+close,volume:+volume};
  });
  const {forecast,higherCount}=analyzeHourly(symbol,bars,end);
  assert.equal(shown.title,'1 小时 · '+({long:'偏多',short:'偏空',neutral:'方向待明'})[forecast.direction]);
  if (forecast.direction==='neutral') {
    assert.deepEqual(shown.rows,[forecast.support,forecast.resistance].map(v=>priceText(v.price)));
    for (const [i,l] of [forecast.support,forecast.resistance].entries()) assert.equal(shown.labels[i].includes('估算'),l.estimated);
  } else {
    const plan=forecast[forecast.direction];
    assert.deepEqual(shown.rows,[priceText(plan.zoneLow)+' – '+priceText(plan.zoneHigh),priceText(plan.triggerPrice),
      priceText(plan.invalidationPrice),...plan.targets.map(t=>priceText(t.price))]);
    plan.targets.forEach((t,i)=>assert.equal(shown.labels[i+3].includes('估算'),t.estimated));
  }
  await activate(app,'#rule-dialog [data-close]');
  await closed(app);
  return {symbol,closedAt:utc(end),lastClose:rows.at(-1)[4],hourly:rows.length,higherCount,
    model:forecast.modelVersion,direction:forecast.direction,context:shown.context,labels:shown.labels,values:shown.rows};
}
async function measure(exe, identity, hasTrend) {
  const root=join(process.env.APPDATA,identity);
  await mkdir(root,{recursive:true});
  const settings=join(root,'settings.json');
  const old=await readFile(settings).catch(e=>{if(e.code!=='ENOENT')throw e;return null;});
  const config={version:hasTrend?2:1,watchlist:bases.map(base=>({exchange:'binance',base,symbol:base+'USDT',quote:'USDT'})),
    rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[160,160],opacity:100,alwaysOnTop:false}};
  const profile=await mkdtemp(join(tmpdir(),'tick-trend-release-'));
  const report={identity,profile,snapshots:[],intervals:[]};
  try {
    await writeFile(settings,JSON.stringify(config));
    await withDesktop(resolve(exe),profile,{},async app=>{
      const quotes=()=>app.invoke('quote_snapshot');
      const first=await until(async()=>{
        const r=await quotes(); return r.length===3 && r.every(q=>q.price && !q.stale) && r;
      },'BTC、ETH、SOL 公网报价',60000);
      await until(async()=> (await quotes()).every((q,i)=>q.timeMs>first[i].timeMs && !q.stale),'三个币种再次收到有效报价',65000);
      if(chartQA){
        for (const base of bases.slice(0,2)) {
          await activate(app,'[data-symbol="'+base+'USDT"] .quote-row');
          await activate(app,'#trend-tab');
          await until(()=>app.evaluate("Boolean(document.querySelector('#trend-content .trend-time'))"),base+' 小时趋势',45000);
          report.snapshots.push(await app.evaluate("document.querySelector('#trend-content .trend-time').textContent"));
          await activate(app,'#rule-dialog [data-close]');
          await closed(app);
        }
      } else if(hasTrend){
        await app.startCounts();
        assert.deepEqual(await app.counts(),{requests:0,calculations:0});
        for(const base of bases.slice(0,2)) report.snapshots.push(await verifyPair(app,base));
        report.visible=await app.counts();
        assert.deepEqual(report.visible,{requests:2,calculations:2});
        await app.stopCounts();
      } else {
        for(const base of bases.slice(0,2)){
          await activate(app,'[data-symbol="'+base+'USDT"] .quote-row');
          await until(()=>app.evaluate('innerWidth===420'),'旧版单币详情');
          await activate(app,'#rule-dialog [data-close]');
          await closed(app);
        }
      }
      await closed(app);
      await app.invoke('control_window',{action:'minimize'}); await delay(2000);
      await until(()=>windows('minimized','',String(app.pid)),'窗口已收起');
      await delay(12500);
      let from=windows('usage','',String(app.pid));
      for(let i=0;i<3;i++) {
        await delay(12500); const to=windows('usage','',String(app.pid));
        assert.equal(windows('minimized','',String(app.pid)),true);
        const elapsed=to.ticks-from.ticks;
        report.intervals.push({seconds:+(elapsed/1e7).toFixed(2),oneCoreCpuPct:+((to.cpu-from.cpu)/elapsed*100).toFixed(2),
          processes:to.count,privateMiB:+(to.privateBytes/1048576).toFixed(1)});
        from=to;
      }
    });
    if (hasTrend && !chartQA) {
      // A fresh process keeps navigation and profiling outside the timed samples.
      await withDesktop(resolve(exe),profile,{},async app=>{
        await until(()=>app.evaluate("Boolean(document.querySelector('[data-symbol=ETHUSDT] .quote-row'))"),'ETH 行情行');
        await app.startCounts();
        await activate(app,'[data-symbol="ETHUSDT"] .quote-row');
        await activate(app,'#trend-tab');
        await until(()=>app.evaluate("Boolean(document.querySelector('#trend-content .trend-time'))"),'ETH 趋势就绪',35000);
        assert.deepEqual(await app.counts(),{requests:1,calculations:1});
        await app.invoke('control_window',{action:'minimize'});
        await until(()=>windows('minimized','',String(app.pid)),'趋势页最小化');
        await delay(5000);
        assert.equal(windows('minimized','',String(app.pid)),true);
        report.hidden=await app.counts();
        assert.deepEqual(report.hidden,{requests:0,calculations:0});
        await app.stopCounts();
      });
    }
  } finally {
    if (old===null) await unlink(settings); else await writeFile(settings,old);
  }
  console.log(JSON.stringify(report));
}
// A dash skips a completed installation when repeating one side of the comparison.
if (chartQA) {
  assert.equal(oldExe,'-');
  assert.match(newExe, /[\\/]tick-chart-qa\.exe$/i);
  await measure(newExe,'com.cryptocointool.chartqa',true);
} else {
  if(oldExe!=='-') await measure(oldExe,'com.cryptocointool.desktop.tickqa',false);
  if(newExe!=='-') await measure(newExe,'com.cryptocointool.trendperf',true);
}
