// What the Design System page does by itself: it marks the place in the contents, finds a name,
// opens a folded part a link leads to, and says on an example when it does not fit its frame or
// shows nothing. Plain script, no build step; the page is complete without it.
//
// The attributes it sets are named in `data-dfw-own` of their element: an update in the Studio
// leaves them as they are. What it adds carries `data-dfw-ui`.
(() => {
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const narrow = matchMedia('(max-width: 1099px)');
  const nav = $('.ds-nav');
  const menu = $('details', nav);
  const body = $('.ds-nav__body', nav);
  const find = $('input', nav);

  /* ------------------------------------------------------------------ contents */

  /** The part of the page that is on screen, when the Studio shows all of it in one tall frame. */
  let view = null;

  /** The link just followed: it is the place until the reader scrolls. */
  let chosen = null;
  let chosenAt = 0;

  /** Mark the last title that is above the upper third of the window, and keep the mark in view. */
  function markPlace() {
    const top = view ? view.top : 0;
    const height = view ? view.height : innerHeight;
    // Near the end of the page the line goes down, so that the last titles get their turn too.
    const left = document.documentElement.scrollHeight - (view ? top : scrollY) - height;
    const line = top + Math.max(Math.min(200, height / 3), height - Math.max(0, left));
    let here = null;
    for (const a of $$('a[href^="#"]', body)) {
      const target = document.getElementById(a.hash.slice(1));
      if (target && target.getBoundingClientRect().top <= line) here = a;
    }
    here = chosen || here;
    const old = $('[aria-current]', body);
    if (here === old) return;
    old?.removeAttribute('aria-current');
    here?.setAttribute('aria-current', 'true');
    $('[data-ds-here]', nav).textContent = here ? here.textContent : '';
    if (!here || narrow.matches) return;
    const a = here.getBoundingClientRect();
    const box = body.getBoundingClientRect();
    if (a.top < box.top + 40 || a.bottom > box.bottom - 40) body.scrollTop += a.top - box.top - box.height / 2;
  }

  let waiting = 0;
  const markSoon = () => {
    cancelAnimationFrame(waiting);
    waiting = requestAnimationFrame(markPlace);
  };
  addEventListener('scroll', markSoon, { passive: true });
  addEventListener('resize', markSoon);

  // In the Studio the canvas moves, not the page: the contents follow what is on screen.
  document.addEventListener('dfw:view', (e) => {
    view = e.detail;
    if (Date.now() - chosenAt > 600) chosen = null;
    if (!narrow.matches) {
      const room = nav.parentElement.scrollHeight - Math.min(view.height, nav.offsetHeight);
      nav.style.transform = `translateY(${Math.max(0, Math.min(view.top, room))}px)`;
      body.style.maxHeight = `${Math.max(240, view.height)}px`;
    }
    markSoon();
  });

  const layMenu = () => (menu.open = !narrow.matches);
  narrow.addEventListener('change', layMenu);
  layMenu();
  body.addEventListener('click', (e) => {
    chosen = e.target.closest('a');
    chosenAt = Date.now();
    if (narrow.matches && chosen) menu.open = false;
    markSoon();
  });
  const moved = () => (chosen = null);
  for (const type of ['wheel', 'touchmove']) addEventListener(type, moved, { passive: true });
  addEventListener('keydown', (e) => /^(Arrow|Page|Home|End| )/.test(e.key) && moved());
  nav.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !narrow.matches || !menu.open) return;
    menu.open = false;
    $('summary', menu).focus();
  });

  /* ------------------------------------------------------------------ search */

  const plain = (text) => text.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replace(/[-_\s]+/g, ' ').trim();

  function search() {
    const words = plain(find.value).split(' ').filter(Boolean);
    const fits = (el) => words.every((w) => plain(el.textContent).includes(w));
    let any = false;
    for (const group of $$('.ds-nav__body > div', nav)) {
      const title = fits($('.ds-nav__group', group));
      const items = $$('li', group);
      for (const li of items) li.hidden = !title && !fits(li);
      group.hidden = !title && items.every((li) => li.hidden);
      any ||= !group.hidden;
    }
    $('.ds-nav__none', nav).textContent = any ? '' : 'Nothing has this name.';
  }
  find.addEventListener('input', search);
  find.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') $$('li a', body).find((a) => !a.closest('[hidden]'))?.click();
    if (e.key === 'Escape' && find.value) {
      e.stopPropagation();
      find.value = '';
      search();
    }
  });

  /* ------------------------------------------------------------------ folded parts */

  /** Open every folded part around the element a link leads to. */
  function unfold(id) {
    const target = id && document.getElementById(decodeURIComponent(id));
    for (let d = target?.closest('details'); d; d = d.parentElement.closest('details')) d.open = true;
    return target;
  }
  const toAddress = () => unfold(location.hash.slice(1))?.scrollIntoView({ block: 'start' });
  addEventListener('hashchange', toAddress);
  // Before the browser follows the link, so that it finds the row in its place.
  document.addEventListener('click', (e) => {
    const a = e.target.closest?.('a[href^="#"]');
    if (a && !a.closest('.ds-live')) unfold(a.hash.slice(1));
  });
  // On paper everything is open, its pictures too: they come once the page itself is there.
  const loadRest = () => {
    for (const img of $$('.ds-assets img[loading]')) img.loading = 'eager';
  };
  addEventListener('load', () => setTimeout(loadRest, 1000));
  let folded = [];
  addEventListener('beforeprint', () => {
    folded = $$('details.ds-dev:not([open])');
    for (const d of folded) d.open = true;
    loadRest();
  });
  addEventListener('afterprint', () => {
    for (const d of folded) d.open = false;
  });

  /* ------------------------------------------------------------------ assets */

  /** Say so in the place of a picture that cannot be shown. */
  function lost(img, is) {
    const old = $('.ds-lost', img.parentElement);
    if (!is) old?.remove();
    if (!is || old) return;
    const p = Object.assign(document.createElement('span'), { className: 'ds-lost', textContent: 'This file cannot be shown' });
    p.setAttribute('data-dfw-ui', '');
    img.before(p);
  }
  const ofAssets = (e) => e.target instanceof Element && e.target.matches('.ds-assets img');
  for (const type of ['load', 'error']) document.addEventListener(type, (e) => ofAssets(e) && lost(e.target, type === 'error'), true);
  /** The ones that failed before this script ran. */
  const findLost = () => {
    for (const img of $$('.ds-assets img')) if (img.complete && !img.naturalWidth) img.decode().catch(() => lost(img, true));
  };
  findLost();

  /* ------------------------------------------------------------------ examples */

  const NOTES = {
    out: ['Cut off here.', 'This example is wider than its frame. Size it by what holds it, or declare a whole screen.'],
    layer: ['Cut off here.', 'A part laid over this example is wider than its frame. Give it a greatest width of 100%.'],
    tall: ['Cut off here.', 'A part of this example lies above or below its frame.'],
    scroll: ['Wider than this window.', 'Scroll the example sideways to see the rest.'],
    empty: ['Nothing to see in this state.', 'The component shows nothing by itself, like a closed panel. Write an example of it open.'],
  };

  function note(figure, kind) {
    const old = $(':scope > .ds-warn', figure);
    if ((old?.dataset.kind || null) === kind) return;
    old?.remove();
    if (!kind) return;
    const p = Object.assign(document.createElement('p'), { className: 'ds-warn' });
    p.dataset.kind = kind;
    p.setAttribute('data-dfw-ui', '');
    const [title, text] = NOTES[kind];
    p.append(Object.assign(document.createElement('b'), { textContent: title }), ` ${text}`);
    figure.append(p);
  }

  const REPLACED = /^(IMG|SVG|CANVAS|VIDEO|INPUT|SELECT|TEXTAREA|BUTTON|IFRAME)$/i;
  function paints(el, cs) {
    const clear = (c) => c === 'transparent' || c === 'rgba(0, 0, 0, 0)';
    return (
      REPLACED.test(el.tagName) ||
      [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) ||
      !clear(cs.backgroundColor) ||
      cs.backgroundImage !== 'none' ||
      cs.boxShadow !== 'none' ||
      ['Top', 'Right', 'Bottom', 'Left'].some((s) => parseFloat(cs[`border${s}Width`]) > 0 && !clear(cs[`border${s}Color`]))
    );
  }

  /** A part this near to the frame (a tooltip, a menu) belongs to the example; one further off is hidden there. */
  const NEAR = 200;

  /** Whether the part `el` that sticks out is laid over an example that itself fits (a tooltip, a dialog). */
  const isLaid = (el, stage) => {
    let laid = null;
    for (let a = el; a && a !== stage; a = a.parentElement) if (/absolute|fixed/.test(getComputedStyle(a).position)) laid = a;
    if (!laid || laid.parentElement === stage) return !!laid;
    const [box, holder] = [stage.getBoundingClientRect(), laid.parentElement.getBoundingClientRect()];
    return holder.left >= box.left - 1 && holder.right <= box.right + 1;
  };

  /**
   * How far the parts of an example reach out of its frame, and whether it shows anything. A part
   * wholly beside the frame is not in the example (a closed drawer, a text for screen readers).
   */
  function reach(stage) {
    const box = stage.getBoundingClientRect();
    const clips = new Map();
    const clipOf = (el) => {
      if (!el || el === stage) return null;
      if (clips.has(el)) return clips.get(el);
      const cs = getComputedStyle(el);
      let r = clipOf(el.parentElement);
      if (cs.overflowX !== 'visible' || cs.overflowY !== 'visible') {
        const b = el.getBoundingClientRect();
        r = r
          ? { left: Math.max(r.left, b.left), right: Math.min(r.right, b.right), top: Math.max(r.top, b.top), bottom: Math.min(r.bottom, b.bottom) }
          : b;
      }
      clips.set(el, r);
      return r;
    };
    const res = { shows: false, left: 0, side: 0, top: 0, bottom: 0, beside: false, part: null };
    for (const el of stage.querySelectorAll('*')) {
      if (el.closest('svg') && el.tagName !== 'svg') continue;
      if (!el.checkVisibility({ visibilityProperty: true })) continue;
      const own = el.getBoundingClientRect();
      const clip = clipOf(el.parentElement);
      const r = clip
        ? { left: Math.max(own.left, clip.left), right: Math.min(own.right, clip.right), top: Math.max(own.top, clip.top), bottom: Math.min(own.bottom, clip.bottom) }
        : own;
      if (r.right - r.left <= 1 || r.bottom - r.top <= 1) continue;
      const cs = getComputedStyle(el);
      if (Number(cs.opacity) === 0 || !paints(el, cs)) continue;
      const beside = Math.max(box.left - r.right, r.left - box.right);
      const above = Math.max(box.top - r.bottom, r.top - box.bottom);
      if (beside > -1) {
        res.beside ||= beside < NEAR && above < -1;
        continue;
      }
      if (above > NEAR) continue;
      if (above < -1) res.shows = true;
      if (el.closest('[aria-hidden="true"]')) continue;
      res.top = Math.max(res.top, box.top - r.top);
      res.bottom = Math.max(res.bottom, r.bottom - box.bottom);
      if (above > -1) continue;
      const side = Math.max(box.left - r.left, r.right - box.right);
      if (side > res.side) Object.assign(res, { side, part: el });
      res.left = Math.max(res.left, box.left - r.left);
    }
    return res;
  }

  /**
   * Give an example the room its parts need, where that helps: a frame over the whole width, more
   * ground at the left for what hangs over its trigger, and above and below. Room that brings
   * nothing into the frame (it moves along, as a closed sheet at the lower edge) is taken back.
   */
  function settle(figure, stage) {
    const pad = (side, more) => (stage.style[side] = `${Math.ceil(parseFloat(getComputedStyle(stage)[side]) + more)}px`);
    /** The example in a frame as wide as it can be, or not, with this much more ground at the left. */
    const lay = (wide, left) => {
      figure.style.flexBasis = wide ? '100%' : '';
      stage.style.padding = '';
      if (left) pad('paddingLeft', left + 24);
      return reach(stage);
    };
    let r = lay(false, 0);
    if (r.side > 1 || r.beside) {
      const left = r.left > 1 && isLaid(r.part, stage) ? r.left : 0;
      const own = r;
      r = lay(true, 0);
      const fits = () => r.side <= 1 && !r.beside;
      if (!fits() && left) r = lay(false, left);
      if (!fits() && left) r = lay(true, left);
      // It does not fit: as wide as it can be when that shows more of it.
      if (!fits()) r = lay(true, 0);
      if (!fits() && r.side >= own.side - 1 && r.beside === own.beside) r = lay(false, 0);
    }
    for (let i = 0; i < 3 && (r.top > 1 || r.bottom > 1); i++) {
      const before = [stage.style.paddingTop, stage.style.paddingBottom];
      if (r.top > 1) pad('paddingTop', r.top + 24);
      if (r.bottom > 1) pad('paddingBottom', r.bottom + 24);
      const grown = reach(stage);
      if (grown.top + grown.bottom > (r.top + r.bottom) / 2) {
        [stage.style.paddingTop, stage.style.paddingBottom] = before;
        break;
      }
      r = grown;
    }
    return r;
  }

  /** Look at every example; the layout check of dfw reads the result. */
  function examples() {
    const out = [];
    for (const stage of $$('.ds-stage')) {
      const figure = stage.parentElement;
      const card = figure.closest('.ds-comp');
      const fact = { component: card.id.slice(2), name: figure.dataset.dsName, out: 0, part: '', layer: false, empty: false };
      out.push(fact);
      const screen = stage.classList.contains('ds-stage--screen');
      if (!screen) stage.scrollLeft = 0;
      const r = screen ? reach(stage) : settle(figure, stage);
      fact.empty = !r.shows;
      const scrolls = /auto|scroll/.test(getComputedStyle(stage).overflowX) && stage.scrollWidth > stage.clientWidth + 1;
      let kind = null;
      if (!screen) {
        // Only what nobody can reach at the sides is an error.
        fact.out = Math.round(scrolls ? r.left : r.side);
        const at = r.part?.closest('[data-dfw-component]');
        fact.part = at ? at.dataset.dfwComponent + (at.dataset.dfwVariant ? `/${at.dataset.dfwVariant}` : '') : '';
        fact.layer = fact.out > 1 && isLaid(r.part, stage);
        fact.variants = !!stage.querySelector(`[data-dfw-component="${CSS.escape(fact.component)}"][data-dfw-variant]`);
        if (scrolls) kind = 'scroll';
        else if (fact.out > 1) kind = fact.layer ? 'layer' : 'out';
        else if (r.top > 1 || r.bottom > 1) kind = 'tall';
      }
      if (scrolls) stage.tabIndex = 0;
      else stage.removeAttribute('tabindex');
      note(figure, fact.empty ? 'empty' : kind);
    }
    return out;
  }
  window.dfwExamples = examples;

  let later = 0;
  const lookSoon = () => {
    clearTimeout(later);
    later = setTimeout(() => {
      examples();
      markPlace();
    }, 120);
  };
  addEventListener('resize', lookSoon);
  addEventListener('load', lookSoon);
  document.fonts?.ready.then(lookSoon);
  // The Studio changed the page in place.
  document.addEventListener('dfw:patched', () => {
    search();
    findLost();
    lookSoon();
  });

  if (location.hash) toAddress();
  markPlace();
})();
