import {placePriceTags} from './chart-levels.mjs';
import {ruleLabel} from './alert-conditions.mjs';

const number=raw=>raw.replace(/(\.\d*?)0+$/,'$1').replace(/\.$/,'');
const sign=rule=>rule.comparison==='atOrBelow'?'≤':'≥';
const source=rule=>rule.origin?.interval??'手动';
export function groupRules(symbol,rules){
  const map=new Map();
  for(const rule of rules){
    if(rule.status!=='enabled' || rule.pair.symbol!==symbol || (rule.source??'spot')!=='spot')continue;
    const key=number(String(rule.target));
    if(!map.has(key))map.set(key,{key,price:Number(key),rules:[]});
    map.get(key).rules.push(rule);
  }
  return [...map.values()];
}

export function alertLabels(root,edit){
  const wrap=document.createElement('div');
  wrap.className='chart-alerts';root.append(wrap);
  let signature;
  return (groups,geom)=>{
    // Keep the active selector stable across tick and price updates.
    const key=JSON.stringify(groups.map(g=>[g.key,g.rules.map(r=>[r.id,r.comparison,source(r),r.kind])]));
    if(signature!==key){
      signature=key;
      wrap.replaceChildren(...groups.map(g=>{
        const [first]=g.rules,one=g.rules.length===1;
        const node=document.createElement(one?'button':'select');
        node.dataset.target=g.key;
        const title='🔔 '+(one?source(first)+' '+sign(first)+' ':g.rules.length+' 档 · ')+g.key;
        node.title=title;node.setAttribute('aria-label','编辑提醒 '+title);
        if(one){
          node.textContent=title;node.dataset.rule=first.id;node.onclick=()=>edit(first.id);
        }else{
          const prompt=new Option(title,'');prompt.disabled=true;node.append(prompt);
          for(const r of g.rules){
            node.append(new Option('#'+r.id+' · '+source(r)+' '+ruleLabel(r)+' '+sign(r)+' '+g.key,r.id));
          }
          node.selectedIndex=0;
          node.onchange=()=>{const id=Number(node.value);node.selectedIndex=0;edit(id);};
        }
        return node;
      }));
    }
    if(!groups.length)return [];
    const stack=groups.length*23>geom.main-6;
    wrap.classList.toggle('stack',stack);
    const placed=placePriceTags(groups.map((g,i)=>({i,anchorY:geom.y(g.price),height:21})),3,geom.main-3);
    wrap.style.maxHeight=geom.main-6+'px';
    for(const t of placed)wrap.children[t.i].style.top=stack?'auto':t.boxY+'px';
    return placed;
  };
}
