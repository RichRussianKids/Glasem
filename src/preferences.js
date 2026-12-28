// No account data is needed. Only our display preferences are persisted.
function preferences(bar, change) {
  const key = 'glasem.appearance.v1';
  const defaults = { layout:'panels', zoom:90, blur:24, corners:22, enabled:true, color:'#244869', tint:0, auto:false };
  let saved;
  try { saved = JSON.parse(localStorage.getItem(key)); } catch {}
  const state = {...defaults};
  if (['classic','mirror','middle','studio','compact'].includes(saved?.layout)) state.layout = saved.layout;
  if (/^#[0-9a-f]{6}$/i.test(saved?.color)) state.color=saved.color;
  if (saved?.auto===true) state.auto=true;
  if (saved?.enabled === false) state.enabled = false;
  for (const [k,min,max] of [['zoom',70,130],['blur',1,48],['tint',0,80],['corners',0,40]]) {
    if (Number.isInteger(saved?.[k]) && saved[k]>=min && saved[k]<=max) state[k]=saved[k];
  }
  const el = (parent, tag, text) => {
    const node = document.createElement(tag);
    if (text) node.textContent = text;
    parent.append(node);
    return node;
  };
  const button = (parent,title,glyph,click) => {
    const node = el(parent,'button',glyph);
    node.title = title;
    node.setAttribute('aria-label',title);
    node.onclick = click;
    return node;
  };
  const pane = el(document.body,'section');
  pane.id = 'glasem-settings';
  pane.setAttribute('aria-label','Оформление Glasem');
  pane.hidden = true;
  const toggle = () => {
    pane.hidden = !pane.hidden;
    gear.setAttribute('aria-expanded',String(!pane.hidden));
    if (!pane.hidden) layout[state.layout].focus({preventScroll:true});
  };
  const gear = button(bar,'Оформление Glasem (Ctrl+,)','⚙',toggle);
  gear.id = 'glasem-gear';
  gear.setAttribute('aria-expanded','false');
  let auto;
  const commit = () => {
    try { localStorage.setItem(key,JSON.stringify(state)); } catch {}
    for (const mode of Object.keys(layout)) layout[mode].setAttribute('aria-pressed',String(state.layout===mode));
    enabled.checked = state.enabled;
    enabledLabel.textContent = state.enabled ? 'Размытие включено' : 'Размытие выключено';
    tint.value=state.tint;
    tintText.textContent=state.tint+'%';
    color.value=state.color;
    updates.checked=state.auto;
    if (auto!==state.auto) {
      auto=state.auto;
      if (auto) {status.textContent='Проверяю…'; send('update');}
      else {status.textContent=''; send('cancel-update');}
    }
    zoom.value = state.zoom;
    corners.value=state.corners;
    curve.textContent=state.corners+' px';
    radius.value = state.blur;
    radius.disabled = !state.enabled;
    percent.textContent = state.zoom+'%';
    pixels.textContent = state.enabled ? state.blur+' px' : 'Выкл.';
    switcher.setAttribute('aria-pressed',String(state.layout==='panels'));
    change(state);
  };
  const swap = () => { state.layout = state.layout==='panels' ? 'classic' : 'panels'; commit(); };
  const switcher = button(bar,'Сменить раскладку','◫',swap);
  const title = el(pane,'header','Оформление');
  button(title,'Закрыть настройки','×',toggle);
  const modes = el(pane,'div');
  const layout = {
    panels:button(modes,'Три панели','Glasem',()=>{ state.layout='panels'; commit(); }),
    classic:button(modes,'Обычная раскладка Telegram','Telegram',()=>{ state.layout='classic'; commit(); }),
    mirror:button(modes,'Чаты справа','Зеркало',()=>{state.layout='mirror';commit();}),
    middle:button(modes,'Папки между списком и чатом','Центр',()=>{state.layout='middle';commit();}),
    studio:button(modes,'Горизонтальные папки','Студия',()=>{state.layout='studio';commit();}),
    compact:button(modes,'Аватары и папки снизу','Компакт',()=>{state.layout='compact';commit();})
  };
  const range = (caption,min,max,step) => {
    const row = el(pane,'label',caption);
    const value = el(row,'output');
    const input = el(row,'input');
    input.type='range';
    input.min=min;
    input.max=max;
    input.step=step;
    input.setAttribute('aria-label',caption);
    return [input,value];
  };
  const [zoom,percent] = range('Масштаб интерфейса',70,130,5);
  zoom.oninput=()=>{ percent.textContent=zoom.value+'%'; };
  // Zoom only on release so the thumb stays under the pointer during dragging.
  zoom.onchange=()=>{ state.zoom=Number(zoom.value); commit(); };
  const [corners,curve]=range('Скругление углов',0,40,1);
  corners.oninput=()=>{state.corners=Number(corners.value);commit();};
  const label = el(pane,'label');
  const enabledLabel=el(label,'span');
  const enabled = el(label,'input');
  enabled.type='checkbox';
  enabled.onchange=()=>{ state.enabled=enabled.checked; commit(); };
  const [radius,pixels] = range('Сила размытия',1,48,1);
  radius.oninput=()=>{ state.blur=Number(radius.value); commit(); };
  const color=el(el(pane,'label','Tint · цвет стекла'),'input');
  color.type='color';
  color.oninput=()=>{state.color=color.value;if (!state.tint) state.tint=25;commit();};
  const [tint,tintText]=range('Интенсивность',0,80,1);
  tint.oninput=()=>{state.tint=Number(tint.value);commit();};
  const updates=el(el(pane,'label','Автообновление Glasem'),'input');
  updates.type='checkbox';
  updates.onchange=()=>{state.auto=updates.checked;commit();};
  const status=el(pane,'small');
  status.id='glasem-update-status';
  status.setAttribute('role','status');
  el(pane,'small','При запуске проверяет GitHub. Установка при выходе.');
  const footer = el(pane,'footer');
  button(footer,'Сбросить настройки','Сбросить',()=>{ Object.assign(state,defaults); commit(); });
  button(footer,'Готово','Готово',toggle);
  window.addEventListener('pointerdown', e => {
    if (!pane.hidden && !pane.contains(e.target) && !bar.contains(e.target)) toggle();
  },true);
  window.addEventListener('keydown', e => {
    if (e.ctrlKey && e.code==='Comma') {
      e.preventDefault(); e.stopPropagation(); toggle();
    } else if (!pane.hidden && e.key==='Escape') {
      e.preventDefault(); e.stopPropagation(); toggle(); gear.focus();
    }
  },true);
  commit();
}
