// No account data is needed. Only our display preferences are persisted.
function preferences(bar, change) {
  const key = 'glasem.appearance.v1';
  const defaults = { layout:'panels', zoom:90, blur:24, enabled:true };
  let saved;
  try { saved = JSON.parse(localStorage.getItem(key)); } catch {}
  const state = {...defaults};
  if (saved?.layout === 'classic') state.layout = 'classic';
  if (saved?.enabled === false) state.enabled = false;
  for (const [k,min,max] of [['zoom',70,130],['blur',1,48]]) {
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
  const commit = () => {
    try { localStorage.setItem(key,JSON.stringify(state)); } catch {}
    for (const mode of Object.keys(layout)) layout[mode].setAttribute('aria-pressed',String(state.layout===mode));
    enabled.checked = state.enabled;
    zoom.value = state.zoom;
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
    classic:button(modes,'Обычная раскладка Telegram','Telegram',()=>{ state.layout='classic'; commit(); })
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
  const label = el(pane,'label','Размытие');
  const enabled = el(label,'input');
  enabled.type='checkbox';
  enabled.onchange=()=>{ state.enabled=enabled.checked; commit(); };
  const [radius,pixels] = range('Сила размытия',1,48,1);
  radius.oninput=()=>{ state.blur=Number(radius.value); commit(); };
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
