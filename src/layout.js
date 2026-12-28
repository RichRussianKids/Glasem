(() => {
  if (top !== self || !(location.origin === 'https://web.telegram.org' && location.pathname.startsWith('/k/') ||
      location.href === 'about:blank' && false /*TEST_ONLY*/)) return;

  const send = name => window.ipc.postMessage(name);
  /*GLASEM_PREFS*/
  function mount() {
    let moving = false;
    window.addEventListener('pointerdown', e => {
      moving = e.altKey && e.button === 0 && e.isTrusted;
      if (!moving) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      send('drag');
    }, true);
    window.addEventListener('click', e => {
      if (moving && e.detail) {
        e.preventDefault();
        e.stopImmediatePropagation();
        moving = false;
      }
    }, true);
    // The folded story stack is a sibling of the search row. Web K caches
    // its position before a zoom or layout change. Keep the expanded list intact.
    function alignStories() {
      const stack=document.querySelector('#column-left .item-main .stories-list [style*="--progress"]');
      if (!stack) return;
      const input=document.querySelector('#column-left .main-search-row .input-search-input');
      if (!input || input.offsetWidth===0 || Number(stack.style.getPropertyValue('--progress'))<0.99) {
        stack.style.removeProperty('translate');
        return;
      }
      const avatars=Array.from(stack.querySelectorAll('.avatar'), a=>a.getBoundingClientRect())
        .filter(a=>a.width>10 && a.width<45);
      if (!avatars.length) return;
      const last=avatars.reduce((a,b)=>a.right>b.right?a:b);
      const rect=input.getBoundingClientRect();
      const [x,y]=stack.style.translate.split(' ').map(parseFloat);
      const dx=Math.round((x||0)+rect.right-7-last.right);
      const dy=Math.round((y||0)+rect.top+(rect.height-last.height)/2-last.top);
      if (Math.abs(dx)<rect.width && Math.abs(dy)<80) stack.style.translate=dx+'px '+dy+'px';
    }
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
    const menu = document.createElement('section');
    menu.title = 'Меню';
    menu.className = 'g-menu';
    // Keep the real Web K trigger under the pointer. The menu controller
    // measures this element when placing and auto-closing the popup.
    let anchor, trigger;
    function dockMenu(left, dock) {
      if (anchor && (!dock || !left?.contains(anchor) || !trigger.classList.contains('is-visible'))) {
        anchor.replaceWith(trigger);
        anchor=trigger=null;
      }
      if (!dock || trigger) return;
      const target=left.querySelector('.sidebar-tools-button.is-visible');
      if (!target) return;
      anchor=document.createComment('Glasem menu');
      target.replaceWith(anchor);
      trigger=target;
      menu.append(target);
    }
    rail.append(menu);
    const folders = document.createElement('div');
    rail.append(folders);
    folders.addEventListener('wheel',e=>{
      if (folders.scrollWidth>folders.clientWidth && Math.abs(e.deltaY)>Math.abs(e.deltaX)){
        e.preventDefault();folders.scrollLeft+=e.deltaY;
      }
    },{passive:false});
    const folderLabel = tab => {
      const source=tab.querySelector('.text-super') || tab;
      const read=node=>node.nodeType===3 ? node.data : node.dataset?.stickerEmoji ||
        node.dataset?.emoji || node.alt || node.getAttribute?.('aria-label') ||
        Array.from(node.childNodes,read).join('');
      return read(source).trim();
    };
    const segments=new Intl.Segmenter(undefined,{granularity:'grapheme'});
    function renderLabel(parent,label) {
      for (const {segment} of segments.segment(label)) {
        if (!/\p{Extended_Pictographic}|\p{Regional_Indicator}|\u20e3/u.test(segment)) {
          parent.append(segment);
          continue;
        }
        // Use the same on-origin emoji graphics as Telegram Web K on Windows.
        const code=Array.from(segment.replaceAll('\ufe0f',''), c=>c.codePointAt(0).toString(16).padStart(4,'0')).join('-');
        const img=document.createElement('img');
        img.alt=segment;
        img.draggable=false;
        img.className='g-emoji';
        img.onerror=()=>img.replaceWith(segment);
        img.src='assets/img/emoji/'+code+'.png';
        parent.append(img);
      }
    }
    let previous = [], lastMode, observed, restoreCollapse=false;
    const sidebarChange = new MutationObserver(()=>update());
    const update = () => {
      const root = document.getElementById('main-columns');
      const html=document.documentElement;
      const left=root?.querySelector('#column-left');
      if (left && observed!==left) {
        restoreCollapse=false;
        sidebarChange.disconnect();
        sidebarChange.observe(left,{attributes:true,attributeFilter:['class']});
        observed=left;
      }
      const ready = root && root.offsetWidth && root.querySelector('#column-center') && left && !document.body.classList.contains('has-auth-pages') && innerWidth>=925;
      const compact=!!ready && html.dataset.gLayout==='compact';
      // Web K remembers the narrow sidebar independently of our layout.
      // Temporarily release it only while rendering a wide custom sidebar.
      const wide=ready && !compact && html.dataset.gLayout!=='classic';
      if (wide && left.classList.contains('is-collapsed')) {
        restoreCollapse=true;
        left.classList.remove('is-collapsed');
      } else if (!wide && restoreCollapse && left) {
        restoreCollapse=false;
        left.classList.add('is-collapsed');
      }
      const expanded=compact && left.classList.contains('has-open-tabs');
      html.classList.toggle('g-compact',compact);
      html.classList.toggle('g-expanded',expanded);
      style.disabled=html.dataset.gLayout==='classic' && !compact;
      rail.hidden=style.disabled;
      const active = ready && !style.disabled;
      const overlay = active && document.querySelector('.popup.active, .popup-container.active, .media-viewer-whole.active, .btn-menu.active, .overlay.active, .contextmenu.active, body.is-overlay-open, body.is-media-viewer-open, body.is-right-column-shown, [role="dialog"][aria-modal="true"]');
      alignStories();
      const mode = active && !expanded && !overlay && !trigger?.classList.contains('menu-open') && document.getElementById('glasem-settings').hidden ? (compact?'compact':html.dataset.gLayout) : 'solid';
      if (mode !== lastMode) { send(mode); lastMode = mode; }
      if (!active) {dockMenu(left,false);return;}
      if (rail.parentElement !== root) root.append(rail);
      const builtIn = !!document.querySelector('#folders-sidebar .folders-sidebar__menu-button');
      root.classList.toggle('g-native', builtIn);
      dockMenu(left,!builtIn);
      if (builtIn) return;
      // Mirror the user's real folder tabs only. No chat rows or login fields are inspected.
      const selector = '#folders-tabs .menu-horizontal-div-item';
      const tabs = Array.from(root.querySelectorAll(selector));
      const labels = tabs.map(folderLabel);
      if (!tabs.length) labels.push(document.documentElement.lang.startsWith('ru') ? 'Чаты' : 'Chats');
      if (labels.length !== previous.length || labels.some((label, i) => label !== previous[i])) {
        previous = labels;
        folders.replaceChildren(...labels.map((label, i) => {
          const button = document.createElement('button');
          button.title = label;
          const caption = document.createElement('span');
          renderLabel(caption,label);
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
    let scale, radius, timer, corners, wash, tintTimer;
    preferences(bar, state => {
      style.disabled = state.layout === 'classic';
      rail.hidden = style.disabled;
      const html = document.documentElement;
      html.dataset.gLayout = state.layout;
      if (corners!==state.corners) {
        corners=state.corners;
        html.style.setProperty('--curve',corners+'px');
        send('corners:'+corners);
      }
      html.style.setProperty('--g-tint',state.color);
      html.style.setProperty('--g-strength',state.tint+'%');
      const tone=state.tint*16777216+parseInt(state.color.slice(1),16);
      if (wash!==tone) {
        wash=tone;
        clearTimeout(tintTimer);
        tintTimer=setTimeout(()=>send('tint:'+tone),90);
      }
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
    new MutationObserver(update).observe(document.getElementById('glasem-settings'),{attributes:true,attributeFilter:['hidden']});
    window.addEventListener('resize', update);
    new MutationObserver(update).observe(document.documentElement,{attributes:true,attributeFilter:['class']});
    setInterval(update, 350);
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount, {once:true});
  else mount();
})();
