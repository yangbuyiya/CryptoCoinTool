// placePriceTags adapted from Trend Workbench d93677c chart-level-layout.ts,
// Copyright 2026 DeFi狙击手, Apache-2.0. TICK adds compact and expanded labels.
import {priceText,triggers} from './trend-view.mjs';

export function placePriceTags(tags,top,bottom){
  const sorted=[...tags].sort((a,b)=>a.anchorY-b.anchorY);
  const height=sorted.reduce((sum,t)=>sum+t.height,0);
  const gap=Math.max(0,Math.min(4,(bottom-top-height)/Math.max(1,sorted.length-1)));
  const placed=sorted.map(t=>{
    const boxY=Math.max(top,t.anchorY-t.height/2);
    top=boxY+t.height+gap;
    return {...t,boxY};
  });
  for(const tag of [...placed].reverse()){
    tag.boxY=Math.min(tag.boxY,bottom-tag.height);
    bottom=tag.boxY-gap;
  }
  return placed;
}

export function levelsFor(view,side,history){
  const result=view.entry?.result, f=result?.forecast;
  if(history || !f || f.status!=='ready' || result.count<35)return [];
  if(f.direction==='neutral')return [['support','支撑'],['resistance','阻力']].flatMap(([id,name])=>{
    const level=f[id];
    return level?[{id,name,price:level.price,estimated:level.estimated}]:[];
  });
  const p=f[side]?.status==='ready'?f[side]:f[f.direction];
  if(p?.status!=='ready')return [];
  const action=view.state==='ready' && !view.quote?.stale;
  return [
    {id:'entry',name:'入场区间',price:p.triggerPrice,estimated:p.anchor?.estimated,
      range:[p.zoneLow,p.zoneHigh],condition:triggers[p.triggerRule]+' '+priceText(p.triggerPrice)},
    {id:'stop',name:'止损',price:p.invalidationPrice,side:p.side,action},
    ...p.targets.map((t,i)=>({id:i?'tp2':'tp1',name:i?'第二止盈':'第一止盈',
      price:t.price,estimated:t.estimated,side:p.side,action})),
  ];
}

export function createLabels(root,activate){
  const container=document.createElement('div');
  container.className='chart-levels';
  root.append(container);
  const nodes=new Map();
  return (tags,geom)=>{
    const keys=new Set(tags.map(t=>t.id));
    for(const [id,node] of nodes)if(!keys.has(id)){node.remove();nodes.delete(id);}
    if(!tags.length)return;
    const compact=geom.main<tags.length*39+24;
    const placed=placePriceTags(tags.map(t=>({...t,anchorY:geom.y(t.price),
      height:t.range?46:compact?22:34})),2,geom.main-2);
    for(const t of placed){
      let node=nodes.get(t.id);
      if(!node){
        node=document.createElement(t.side?'button':'div');
        node.dataset.level=t.id;
        container.append(node);nodes.set(t.id,node);
      }
      const name=t.name+(t.estimated?' · 估算':'');
      const value=t.range?t.range.map(priceText).join(' – '):priceText(t.price);
      const key=[name,value,t.condition,compact].join('/');
      if(node.dataset.key!==key){
        node.dataset.key=key;
        const title=document.createElement('span'),amount=document.createElement('strong');
        title.textContent=name; amount.textContent=value;
        node.replaceChildren(title,amount);
        if(t.condition){
          const condition=document.createElement('small');condition.textContent=t.condition;node.append(condition);
        }
        node.title=[name,value,t.condition].filter(Boolean).join(' · ');
      }
      node.classList.toggle('compact',compact && !t.range);
      node.style.top=t.boxY+'px';
      node.style.height=t.height+'px';
      node.style.left=geom.right-geom.reserve+15+'px';
      node.style.width=geom.reserve-20+'px';
      if(t.side){
        node.disabled=!t.action;
        node.onclick=()=>activate(t);
        node.setAttribute('aria-label',node.title+'，设置提醒');
      }
    }
    return placed;
  };
}
