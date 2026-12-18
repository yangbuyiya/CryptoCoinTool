import {element} from '../controls.mjs';
import {bounds,placeCard} from './layout.mjs';

function row(title,value,cls){
  const line=element('div',null,cls);
  line.append(element('span',title),element('b',value));
  return line;
}
function quote(summary){
  const {open,high,low,close,closeLabel,tone}=summary,group=element('div',null,'hover-ohlc');
  group.dataset.tone=tone;
  group.append(row('开',open),row('高',high),row('低',low),row(closeLabel,close));
  return group;
}

export function details({price,hits,extra,profile,summary}){
  const lines=price?['指针价 '+price+' USDT']:[];
  for(const hit of hits)lines.push(hit.label+'  '+hit.text+' USDT');
  if(summary){
    const s=summary;
    lines.push(s.market+' · '+s.interval+' · '+s.status+'　'+s.time,
      '开 '+s.open+'　高 '+s.high+'　低 '+s.low+'　'+s.closeLabel+' '+s.close,
      '涨跌 '+s.change+' ('+s.ratio+')　振幅 '+s.amplitude+'　成交量 '+s.volume);
  }
  if(profile)lines.push('VPVR · '+profile.range+'　'+profile.volume);
  return [...lines,...extra];
}

export function createCard(root){
  const card=element('div');
  card.id='chart-hover';card.hidden=true;
  card.setAttribute('role','tooltip');
  root.append(card);
  function hide(){
    if(card.hidden)return;
    card.hidden=true;card.replaceChildren();
  }
  function show({geom,x,y,price,hits,summary:s,profile,extra}){
    const rects=bounds(root);
    const available=geom.bottom-11;
    const room=Math.max(x,geom.right-geom.reserve-x);
    const width=Math.min(284,Math.max(212,room-22));
    card.style.width=width+'px';
    card.style.maxHeight=available+'px';
    card.classList.toggle('compact',available<272||width<255);
    const content=[],optional=[];
    if(price){
      const pointer=row('指针价',price,'hover-price');
      pointer.append(element('span','USDT'));content.push(pointer);
      for(const hit of hits.slice(0,2)){
        const line=row(hit.label,hit.text,'hover-level');
        line.dataset.side=hit.side;content.push(line);
      }
    }
    if(s){
      const market=row(s.market,s.interval+' · '+s.status,'hover-market');
      const time=element('time',s.time);
      const move=element('div',null,'hover-change');
      const delta=row('涨跌',s.change+' ('+s.ratio+')');
      delta.dataset.tone=s.tone;
      move.append(delta,row('振幅',s.amplitude));
      const vol=row('成交量',s.volume);
      content.push(market,time,quote(s),move,vol);
      optional.push(vol,move);
    }
    if(profile){
      const block=element('div',null,'hover-extra');
      block.dataset.vpvrTip=profile.index;
      block.append(element('div','VPVR · '+profile.range),element('b',profile.volume));
      content.push(block);optional.push(block);
    }
    if(extra.length){
      const block=element('div',null,'hover-extra');
      for(const text of extra.slice(0,6)){
        const line=element('div',text);block.append(line);optional.push(line);
      }
      content.push(block);
    }
    const more=element('div',(hits.length>2?'另有 '+(hits.length-2)+' 项撑压 · ':'')+'按 H 查看全部','hover-more');
    more.hidden=hits.length<=2&&extra.length<=6;
    card.replaceChildren(...content,more);
    card.hidden=false;
    // Fold secondary fields first. All readings stay accessible via the same details panel.
    while(card.scrollHeight>card.clientHeight&&optional.length){
      optional.pop().hidden=true;more.hidden=false;
    }
    const {left,top}=placeCard(geom,x,y,width,card.offsetHeight,rects);
    card.style.transform='translate('+left+'px,'+top+'px)';
  }
  return {show,hide};
}
