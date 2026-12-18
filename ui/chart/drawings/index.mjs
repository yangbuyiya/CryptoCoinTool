import {element,fileStore} from '../controls.mjs';
import {priceText} from '../../trend-view.mjs';
import {complete,hitAnchor,pickPoint,ratios,readLines} from './model.mjs';
import {renderDrawings} from './render.mjs';
import {drawingMenu} from './menu.mjs';

export function createDrawings({root,canvas,popup,invoke,svg}){
  const trigger=document.querySelector('#chart-fib');
  const layer=svg(canvas,'g',{'clip-path':'url(#structure-clip)','data-fibonacci':''});
  const note=element('div');
  note.id='fib-message';note.setAttribute('role','status');
  root.append(note);
  const store=fileStore('drawings',invoke,notify);
  let drawings,frame,draft,drag,manager,error='',listening=false;
  const current=()=>drawings?.get(frame?.view.symbol)??[];
  const saving=()=>store.save(Object.fromEntries(drawings));
  const say=text=>{note.textContent=text;note.hidden=!text;};
  const intercept=e=>{e.stopImmediatePropagation();e.preventDefault();};

  function refreshMenu(){
    if(!popup.shown(trigger)||!manager?.isConnected)return;
    const scroll=manager.firstChild?.scrollTop||0;
    manager.replaceChildren();
    drawingMenu(manager,{
      ready:!!drawings,lines:current(),error,
      retry:()=>drawings?saving():load(),
      begin(){
        popup.dismiss();
        draft={ratios:[...ratios]};
        say('请选择起点 · Esc 取消');
        paint();
      },
      replace(old,next){
        const items=current().map(line=>line===old?next:line).filter(Boolean);
        commit(items);
      },
    });
    manager.firstChild.scrollTop=scroll;
  }
  function notify(value){
    if(error===value)return;
    error=value;
    trigger.classList.toggle('unsaved',!!error);
    trigger.title=error||'斐波那契回撤';
    refreshMenu();
  }
  async function load(){
    try{
      drawings=readLines(await store.read());
      notify('');
      refreshMenu();
      paint();
    }catch(e){notify(String(e.message||e));}
  }
  function commit(lines){
    if(lines.length)drawings.set(frame.view.symbol,lines);
    else drawings.delete(frame.view.symbol);
    saving();
    refreshMenu();
    paint();
  }

  function paint(){
    const lines=current();
    const active=!!(frame&&(draft||lines.some(item=>!item.hidden)));
    listen(active);
    trigger.setAttribute('aria-pressed',String(!!draft));
    if(!active){layer.replaceChildren();return;}
    const preview=drag?lines.map(line=>line===drag.line?{...line,[drag.key]:drag.point}:line):lines;
    renderDrawings(svg,layer,frame,preview,draft);
  }
  function clearGesture(){
    const pointer=drag?.pointer;
    draft=drag=null;
    if(pointer!=null&&canvas.hasPointerCapture(pointer))canvas.releasePointerCapture(pointer);
    say('');
    canvas.classList.remove('fib-handle','fib-dragging');
  }
  function dismiss(){
    if(!draft&&!drag)return false;
    clearGesture();
    paint();
    return true;
  }

  function down(e){
    if(e.button!==0||drag)return;
    const {offsetX:x,offsetY:y}=e;
    if(draft){
      intercept(e);
      const point=pickPoint(frame,x,y);
      if(!point){say('请在蜡烛主图内选择锚点 · Esc 取消');return;}
      if(!draft.start){
        draft.start=point;
        say('起点 '+priceText(point.price)+' · 请选择终点 · Esc 取消');
        paint();
      }else if(draft.start.price===point.price){
        say('两个锚点不能同价，请重新选择终点');
      }else{
        const line={...draft,end:point,id:crypto.randomUUID(),hidden:false};
        clearGesture();
        commit([...current(),line]);
      }
      return;
    }
    const hit=hitAnchor(frame,current(),x,y);
    if(!hit)return;
    intercept(e);
    drag={...hit,pointer:e.pointerId,point:hit.line[hit.key]};
    canvas.setPointerCapture(e.pointerId);
    canvas.classList.add('fib-dragging');
    say('拖动锚点 · Esc 取消');
  }
  function move(e){
    const {offsetX:x,offsetY:y}=e;
    if(drag){
      if(drag.pointer!==e.pointerId)return;
      intercept(e);
      const point=pickPoint(frame,x,y);
      if(!point)return;
      drag.point=point;
      say(priceText(point.price)+' · 松开保存 · Esc 取消');
      paint();
    }else if(draft?.start){
      draft.end=pickPoint(frame,x,y);
      paint();
    }else if(!draft){
      canvas.classList.toggle('fib-handle',!!hitAnchor(frame,current(),x,y));
    }
  }
  function up(e){
    if(!drag||drag.pointer!==e.pointerId)return;
    intercept(e);
    const {line,key,point}=drag;
    clearGesture();
    const next={...line,[key]:point};
    if(point!==line[key]&&complete(next)){
      commit(current().map(item=>item===line?next:item));
    }else paint();
  }
  const cancel=e=>{if(drag?.pointer===e.pointerId)dismiss();};
  const guarded=e=>{if(draft||drag)intercept(e);};
  const handlers={pointerdown:down,pointermove:move,pointerup:up,pointercancel:cancel,
    lostpointercapture:cancel,dblclick:guarded,wheel:guarded};
  function listen(value){
    if(listening===value)return;
    listening=value;
    for(const [event,fn] of Object.entries(handlers)){
      if(value)canvas.addEventListener(event,fn,{capture:true,passive:false});
      else canvas.removeEventListener(event,fn,true);
    }
    if(!value)canvas.classList.remove('fib-handle');
  }

  function hide(){
    if(popup.shown(trigger))popup.dismiss(false);
    clearGesture();
    listen(false);
    frame=manager=null;
    trigger.disabled=true;
    trigger.setAttribute('aria-pressed','false');
    layer.replaceChildren();
  }
  function draw(context){
    if(frame&&(frame.view.symbol!==context.view.symbol||frame.view.interval!==context.view.interval))hide();
    frame=context;
    trigger.disabled=false;
    paint();
  }
  trigger.onclick=()=>{
    dismiss();
    popup.open(trigger,'斐波那契回撤',panel=>{
      manager=element('div',null,'fib-container');
      panel.append(manager);
      refreshMenu();
      return ()=>{manager=null;};
    });
  };
  hide();
  load();
  return {draw,dismiss,hide};
}
