export function element(tag,text,cls){
  const node=document.createElement(tag);
  if(text!=null)node.textContent=text;
  if(cls)node.className=cls;
  return node;
}
export function button(text,click,cls){
  const b=element('button',text,cls);b.type='button';b.onclick=click;return b;
}
export function createPopup({root}){
  const panel=element('section',null,'chart-popup');
  panel.hidden=true;panel.setAttribute('role','region');
  root.before(panel);
  let current,dispose;
  function dismiss(focus=true){
    if(!current)return false;
    current.setAttribute('aria-expanded','false');
    if(focus)current.focus();
    current=undefined;panel.hidden=true;panel.replaceChildren();
    dispose?.();dispose=undefined;return true;
  }
  function open(trigger,heading,fill){
    const same=current===trigger;
    dismiss(false);
    if(same)return;
    current=trigger;panel.hidden=false;
    trigger.setAttribute('aria-expanded','true');
    const head=element('header'),close=button('×',()=>dismiss());
    close.setAttribute('aria-label','关闭'+heading);
    head.append(element('strong',heading),close);
    panel.setAttribute('aria-label',heading);
    panel.append(head);
    dispose=fill(panel);
    close.focus({preventScroll:true});
  }
  document.addEventListener('pointerdown',e=>{
    if(current&&!current.contains(e.target)&&!panel.contains(e.target))dismiss(false);
  },true);
  return {open,dismiss,shown:trigger=>current===trigger};
}
export function fileStore(kind,invoke,notify){
  let queue=Promise.resolve();
  return {
    read:()=>invoke('chart_file',{kind}),
    save(data){
      const snapshot=structuredClone(data);
      queue=queue.then(()=>invoke('chart_file',{kind,data:snapshot}))
        .then(()=>notify('')).catch(e=>notify(String(e.message||e)));
      return queue;
    }
  };
}
