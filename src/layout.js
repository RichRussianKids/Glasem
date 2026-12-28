(() => {
  if (top !== self || !(location.origin === 'https://web.telegram.org' && location.pathname.startsWith('/k/') ||
      location.href === 'about:blank' && false /*TEST_ONLY*/)) return;

  const send = name => window.ipc.postMessage(name);
  /*GLASEM_PREFS*/
  function mount() {
    const frame = document.createElement('style');
    const style = document.createElement('style');
    const css = `/*GLASEM_STYLE*/`;
    const [colors, chrome, panels] = css.split('/* frame */');
    frame.textContent = chrome;
    style.textContent = colors + panels;
    const glass = document.createElement('style');
    glass.textContent = `/*GLASEM_EFFECTS*/`;
    document.head.append(frame, style, glass);
    const bar = document.createElement('div');
    bar.id = 'glasem-frame';
    const drag = document.createElement('div');
    drag.className = 'g-drag';
    drag.onmousedown = e => { if (!e.button) { e.preventDefault(); send(e.detail > 1 ? 'max' : 'drag'); } };
    bar.append(drag);
    function addControls() {
      for (const [action, title, symbol] of [['min','Свернуть','−'],['max','Развернуть','□'],['close','Закрыть','×']]) {
        const button = document.createElement('button');
        button.title = title;
        button.setAttribute('aria-label', title);
        button.textContent = symbol;
        button.onclick = () => send(action);
        bar.append(button);
      }
    }
    const grip = document.createElement('div');
    grip.id = 'glasem-resize';
    grip.onmousedown = e => { if (!e.button) { e.preventDefault(); send('resize'); } };
    document.body.append(bar, grip);
    const rail = document.createElement('nav');
    rail.id = 'glasem-rail';
    const press = target => {
      if (!target) return;
      if (navigator.maxTouchPoints) target.dispatchEvent(new MouseEvent('mousedown', {bubbles:true,cancelable:true}));
      else target.click();
    };
    const menu = document.createElement('button');
    menu.title = 'Меню';
    menu.className = 'g-menu';
    menu.onclick = () => {
      const target = document.querySelector('#column-left .sidebar-tools-button.is-visible, #column-left .sidebar-back-button.is-visible') ||
        document.querySelector('#column-left .sidebar-tools-button');
      press(target);
    };
    rail.append(menu);
    const folders = document.createElement('div');
    rail.append(folders);
    let previous = [], lastMode;
    const update = () => {
      const root = document.getElementById('main-columns');
      const active = !style.disabled && root && root.offsetWidth && root.querySelector('#column-center') && root.querySelector('#column-left') && !document.body.classList.contains('has-auth-pages') && innerWidth >= 925;
      const overlay = active && document.querySelector('.popup.active, .popup-container.active, .media-viewer-whole.active, .btn-menu.active, .overlay.active, .contextmenu.active, body.is-overlay-open, body.is-media-viewer-open, body.is-right-column-shown, [role="dialog"][aria-modal="true"]');
      const mode = active && !overlay ? 'panels' : 'solid';
      if (mode !== lastMode) { send(mode); lastMode = mode; }
      if (!active) return;
      if (rail.parentElement !== root) root.append(rail);
      const builtIn = !!document.querySelector('#folders-sidebar .folders-sidebar__menu-button');
      root.classList.toggle('g-native', builtIn);
      if (builtIn) return;
      // Mirror the user's real folder tabs only. No chat rows or login fields are inspected.
      const selector = '#folders-tabs .menu-horizontal-div-item';
      const tabs = Array.from(root.querySelectorAll(selector));
      const labels = tabs.map(el => el.querySelector('.text-super')?.textContent || el.textContent);
      if (!tabs.length) labels.push(document.documentElement.lang.startsWith('ru') ? 'Чаты' : 'Chats');
      if (labels.length !== previous.length || labels.some((label, i) => label !== previous[i])) {
        previous = labels;
        folders.replaceChildren(...labels.map((label, i) => {
          const button = document.createElement('button');
          button.title = label;
          const caption = document.createElement('span');
          caption.textContent = label;
          button.append(caption);
          button.onclick = () => {
            const tab = root.querySelectorAll(selector)[i];
            if (tab) press(tab);
            else {
              const back = root.querySelector('#column-left .sidebar-slider-item.active .sidebar-close-button, #column-left .sidebar-back-button.is-visible');
              if (back) press(back);
              else root.querySelector('#folders-container .active .scrollable')?.scrollTo({top:0,behavior:'smooth'});
            }
          };
          return button;
        }));
      }
      Array.from(folders.children).forEach((el,i) => el.classList.toggle('selected', !!tabs[i]?.classList.contains('active')));
    };
    let scale, radius, timer;
    preferences(bar, state => {
      style.disabled = state.layout === 'classic';
      rail.hidden = style.disabled;
      const html = document.documentElement;
      html.classList.toggle('g-classic',style.disabled);
      html.classList.toggle('g-frost',state.enabled);
      html.style.setProperty('--g-blur',state.blur+'px');
      if (state.zoom !== scale) {
        scale = state.zoom;
        send('zoom:'+scale);
      }
      const n = state.enabled ? state.blur : 0;
      if (n !== radius) {
        radius = n;
        clearTimeout(timer);
        timer = setTimeout(()=>send('blur:'+radius),60);
      }
      update();
    });
    addControls();
    window.addEventListener('resize', update);
    setInterval(update, 350);
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount, {once:true});
  else mount();
})();
