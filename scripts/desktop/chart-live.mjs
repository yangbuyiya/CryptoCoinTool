// Only the isolated release identity and its disposable configuration are used.
import assert from 'node:assert/strict';
import {mkdir,mkdtemp,readFile,unlink,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {withDesktop,until} from './session.mjs';
import {intervals} from '../../ui/interval.mjs';

const exe=resolve('src-tauri/target/release/tick-chart-qa.exe');
const profile=await mkdtemp(join(tmpdir(),'tick-chart-live-'));
const root=join(process.env.APPDATA,'com.cryptocointool.chartqa');
await mkdir(root,{recursive:true});
const settings=join(root,'settings.json');
const old=await readFile(settings).catch(e=>{if(e.code!=='ENOENT')throw e;return null;});
try{
  await writeFile(settings,JSON.stringify({version:3,watchlist:[{exchange:'binance',base:'ETH',quote:'USDT',symbol:'ETHUSDT'}],
    rules:[],history:[],nextRuleId:1,window:{size:[312,180],position:[100,100],opacity:100,alwaysOnTop:false}}));
  await withDesktop(exe,profile,{},async app=>{
    await app.click('[data-symbol=ETHUSDT] .quote-row');await app.click('#chart-tab');
    const failed=[];
    for(const [key,name] of Object.entries(intervals)){
      await app.evaluate("(()=>{const s=document.querySelector('#chart-interval');s.value='"+key+"';s.dispatchEvent(new Event('change'))})()");
      try{
        const info=await until(()=>app.evaluate(`(()=>{
          const el=id=>document.querySelector('#chart-'+id);
          return el('direction').textContent.startsWith('${name}') && el('readout').querySelector('em')?.textContent==='形成中'
            && el('close').textContent && [el('direction').textContent,el('close').textContent,+el('plot').dataset.buffer];
        })()`),key,30000);
        console.log(key,info);
        assert.ok(info[2]>0 && info[2]<=800);
        if(key==='1w')assert.doesNotMatch(info[0],/月线 数据不足/);
      }catch(e){
        failed.push(key);
        console.error(e.message,await app.evaluate("document.querySelector('.chart-warning').textContent"));
      }
    }
    assert.deepEqual(failed,[]);
  });
}finally{
  if(old===null)await unlink(settings);else await writeFile(settings,old);
}
