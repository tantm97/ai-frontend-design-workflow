function measure(opts) {
  const vw = innerWidth;
  const vh = innerHeight;
  const vis = (el) => {
    // The content of a closed <details> keeps its box and styles but is skipped by
    // content-visibility: hidden; checkVisibility() sees that (and display:none ancestors).
    if (el.checkVisibility && !el.checkVisibility()) return false;
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) return false;
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  // Stress: grow lists so overflow behaviour is tested, not assumed.
  if (opts.stress) {
    for (const list of document.querySelectorAll('[data-dfw-grow]')) {
      const kids = [...list.children];
      if (!kids.length) continue;
      const target = Number(list.getAttribute('data-dfw-grow')) || 12;
      let i = 0;
      while (list.children.length < target) list.appendChild(kids[i++ % kids.length].cloneNode(true));
    }
  }
  const out = { vw, vh, overlaps: [], clipped: [], spill: [], anchors: [], hOverflow: 0, blocks: [], components: [], content: null, examples: [] };
  // The Design System page looks at its own examples: what sticks out of its frame, what shows nothing.
  if (typeof window.dfwExamples === 'function') out.examples = window.dfwExamples().filter((x) => x.out > 1 || x.empty).slice(0, 60);
  out.hOverflow = Math.max(0, document.documentElement.scrollWidth - vw);
  const label = (el) => el.getAttribute('data-dfw-id') || (el.getAttribute('data-dfw-component') ? `${el.getAttribute('data-dfw-component')}${el.getAttribute('data-dfw-variant') ? `/${el.getAttribute('data-dfw-variant')}` : ''}` : el.tagName.toLowerCase() + (el.className && typeof el.className === 'string' ? '.' + el.className.split(' ')[0] : ''));

  // Content blocks: elements that paint something meaningful (text, media, controls, filled/bordered boxes),
  // excluding page-sized containers.
  // Visible rectangle: the element box clipped by every scrolling/clipping ancestor.
  const visibleRect = (el) => {
    const b = el.getBoundingClientRect();
    let r = { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
    for (let a = el.parentElement; a && a !== document.documentElement; a = a.parentElement) {
      const cs = getComputedStyle(a);
      if (cs.overflowX === 'visible' && cs.overflowY === 'visible') continue;
      const ab = a.getBoundingClientRect();
      r = { left: Math.max(r.left, ab.left), top: Math.max(r.top, ab.top), right: Math.min(r.right, ab.right), bottom: Math.min(r.bottom, ab.bottom) };
      if (r.right <= r.left || r.bottom <= r.top) return null;
    }
    return { ...r, width: r.right - r.left, height: r.bottom - r.top };
  };
  const painted = [];
  for (const el of document.body.querySelectorAll('*')) {
    if (!vis(el)) continue;
    const r = visibleRect(el);
    if (!r || r.width < 1 || r.height < 1) continue;
    // Page-sized wrappers are not content; a large component surface (a card filling a task page) is.
    const comp = el.getAttribute('data-dfw-component');
    if (r.width * r.height > vw * vh * 0.6 && (!comp || /^(app-shell|page|nav)$/.test(comp))) continue;
    const cs = getComputedStyle(el);
    const hasText = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    const replaced = /^(IMG|SVG|INPUT|SELECT|TEXTAREA|BUTTON|CANVAS|VIDEO|svg)$/.test(el.tagName);
    const boxed = (cs.backgroundColor !== 'rgba(0, 0, 0, 0)' && cs.backgroundColor !== 'transparent') || parseFloat(cs.borderTopWidth) > 0 || cs.boxShadow !== 'none';
    if (hasText || replaced || boxed) painted.push({ el, r, hasText, replaced, boxed, cs });
  }
  // Main content region (excluding navigation) for whitespace analysis; blocks outside it are
  // the frame (a header, a footer), not content.
  const main = document.querySelector('main, [role="main"]') || document.body;
  out.blocks = painted.map((p) => ({ x: p.r.left, y: p.r.top + scrollY, w: p.r.width, h: p.r.height, outside: !main.contains(p.el) }));

  // Overlap between leaf content (text/media/controls) that are not nested. Decorative layers
  // (aria-hidden) may sit over content on purpose, like the touch-target check below skips them.
  const decor = (el) => el.closest('[aria-hidden="true"]');
  // What lies over the page on purpose is a layer of its own: a dialog, a message, a bar at the
  // bottom, a small fixed box, a sheet over the whole page. A fixed header, a side bar and a bar
  // along the top belong to the page, wherever they start: it has to leave room for them.
  const DIALOG = 'dialog, [aria-modal="true"], [role="dialog"], [role="alertdialog"]';
  const MESSAGE = '[role="status"], [role="alert"], [aria-live="polite"], [aria-live="assertive"], output';
  const FRAME = 'header, nav, aside, [role="banner"], [role="navigation"], [role="complementary"]';
  const outOfFlow = (el) => /absolute|fixed/.test(getComputedStyle(el).position);
  // The box that lifts a dialog out of the flow: itself, or a wrapper that holds nothing else.
  const lifted = (dialog) => {
    for (let a = dialog; a && a !== document.body; a = a.parentElement) {
      const other = painted.some((p) => (p.hasText || p.replaced) && a.contains(p.el) && !dialog.contains(p.el));
      if (other) return null;
      if (outOfFlow(a)) return a;
    }
    return null;
  };
  const kindOfFixed = (a) => {
    const r = a.getBoundingClientRect();
    if (a.matches(MESSAGE)) return 'message';
    if (r.width * r.height > vw * vh * 0.6) return 'cover';
    if (r.width >= vw * 0.5 && r.top > vh / 2 && r.bottom > vh - 24) return 'bottom';
    const side = r.height > vh * 0.6 && (r.left < 24 || r.right > vw - 24);
    if (side || a.matches(FRAME)) return 'page';
    if (a.querySelector(MESSAGE)) return 'message';
    const top = r.width >= vw * 0.9 && r.bottom < vh / 3;
    return top || a.querySelector(FRAME) ? 'page' : 'box';
  };
  const layers = new Map();
  const layerAt = (a) => {
    if (a.matches(DIALOG)) {
      const el = lifted(a);
      if (el) return { el, kind: 'dialog' };
    }
    if (getComputedStyle(a).position !== 'fixed') return null;
    const kind = kindOfFixed(a);
    return kind === 'page' ? null : { el: a, kind };
  };
  const layerOf = (el) => {
    for (let a = el; a && a !== document.body; a = a.parentElement) {
      if (!layers.has(a)) layers.set(a, layerAt(a));
      if (layers.get(a)) return layers.get(a);
    }
    return null;
  };
  for (const p of painted) p.layer = layerOf(p.el);
  // Whether the layer is painted over `other` where the two meet; where that is out of the window
  // only a negative z-index says that it is not.
  const isAbove = (layer, other, a, b) => {
    const mid = (from, to) => (Math.max(a[from], b[from], 0) + Math.min(a[to], b[to], from === 'left' ? vw : vh)) / 2;
    const stack = document.elementsFromPoint(mid('left', 'right'), mid('top', 'bottom'));
    const at = [layer.el, other].map((el) => stack.findIndex((hit) => el.contains(hit)));
    if (at[0] >= 0 && at[1] >= 0) return at[0] < at[1];
    for (let el = layer.el; el && el !== document.body; el = el.parentElement) if (Number(getComputedStyle(el).zIndex) < 0) return false;
    return true;
  };
  // Whether two things that meet do so on purpose.
  const onPurpose = (a, b) => {
    const [la, lb] = [a.layer, b.layer];
    if (la?.el === lb?.el) return false;
    const over = (layer) => layer?.kind === 'dialog' || layer?.kind === 'cover';
    if (la && lb) return over(la) || over(lb);
    const [layer, other] = la ? [la, b] : [lb, a];
    // With the page at another place something else lies under a bar; see below.
    return layer.kind === 'bottom' || layer.kind === 'cover' || isAbove(layer, other.el, a.r, b.r);
  };
  // A picture of a component that lies under something inside that component is its background: the
  // wall of a room behind the note that hangs on it. Over it, it covers it, and between two
  // components that do not hold each other it is an overlap like any other. What lies over what is
  // asked of the browser, at points the two share, scrolled into the window; an element that takes
  // no pointer is not in its answer, so for the question every element takes it.
  const PICTURE = /^(IMG|SVG|CANVAS|VIDEO)$/i;
  const background = (pic, other) => {
    const holder = PICTURE.test(pic.el.tagName) && pic.el.closest('[data-dfw-component]');
    if (!holder || !holder.contains(other.el)) return false;
    // It is meant as a ground when it is laid out of the flow, alone or in a wrapper, or when all of
    // the other lies on it. Two things of the flow that were pushed together are an overlap.
    let laid = false;
    for (let a = pic.el; a !== holder && !a.contains(other.el); a = a.parentElement) laid ||= outOfFlow(a);
    const [g, o] = [pic.el.getBoundingClientRect(), other.el.getBoundingClientRect()];
    if (!laid && (o.left < g.left - 1 || o.top < g.top - 1 || o.right > g.right + 1 || o.bottom > g.bottom + 1)) return false;
    const all = document.createElement('style');
    all.textContent = '* { pointer-events: auto !important }';
    document.head.append(all);
    const from = [scrollX, scrollY];
    const shared = () => {
      const [a, b] = [pic.el.getBoundingClientRect(), other.el.getBoundingClientRect()];
      return { left: Math.max(a.left, b.left), top: Math.max(a.top, b.top), right: Math.min(a.right, b.right), bottom: Math.min(a.bottom, b.bottom) };
    };
    let under = 0;
    let over = 0;
    for (const [fx, fy] of [[0.5, 0.5], [0.15, 0.15], [0.85, 0.15], [0.15, 0.85], [0.85, 0.85]]) {
      const at = shared();
      scrollTo({ left: from[0], top: scrollY + at.top + (at.bottom - at.top) * fy - vh / 2, behavior: 'instant' });
      const r = shared();
      const stack = document.elementsFromPoint(r.left + (r.right - r.left) * fx, r.top + (r.bottom - r.top) * fy);
      const [p, o] = [stack.indexOf(pic.el), stack.findIndex((hit) => other.el.contains(hit))];
      if (p < 0 || o < 0) continue;
      if (o < p) under++;
      else over++;
    }
    scrollTo({ left: from[0], top: from[1], behavior: 'instant' });
    all.remove();
    return under > 0 && !over;
  };
  const leaves = painted.filter((p) => (p.hasText || p.replaced) && p.cs.position !== 'fixed' && !decor(p.el));
  for (let i = 0; i < leaves.length; i++) {
    for (let j = i + 1; j < leaves.length; j++) {
      const a = leaves[i];
      const b = leaves[j];
      if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
      // Overlap designed inside one component master (e.g. an icon over a select) is intentional.
      const ra = a.el.closest('[data-dfw-component]');
      if (ra && ra === b.el.closest('[data-dfw-component]')) continue;
      const x = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
      const y = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
      if (x > 2 && y > 2 && x * y > 0.15 * Math.min(a.r.width * a.r.height, b.r.width * b.r.height) && !onPurpose(a, b) && !background(a, b) && !background(b, a)) {
        if (out.overlaps.length < 20) out.overlaps.push({ a: label(a.el.closest('[data-dfw-id],[data-dfw-component]') || a.el), b: label(b.el.closest('[data-dfw-id],[data-dfw-component]') || b.el), area: Math.round(x * y) });
      }
    }
  }
  // Boxes: two component instances with a visible box (card, stat, banner, table...) that are not nested
  // must not intrude into each other, even if their texts do not touch yet.
  const boxes = painted.filter((p) => p.boxed && p.el.hasAttribute('data-dfw-component') && !/absolute|fixed/.test(p.cs.position) && !decor(p.el));
  for (let i = 0; i < boxes.length; i++) {
    for (let j = i + 1; j < boxes.length; j++) {
      const a = boxes[i];
      const b = boxes[j];
      if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
      const x = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
      const y = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
      if (x > 2 && y > 2 && out.overlaps.length < 20 && !onPurpose(a, b)) out.overlaps.push({ a: label(a.el), b: label(b.el), area: Math.round(x * y), boxes: true });
    }
  }
  // A bar at the bottom lies over what can be scrolled from under it. What it still covers with
  // everything scrolled to its end cannot be reached: a control there is an overlap.
  const bars = new Set(painted.filter((p) => p.layer?.kind === 'bottom').map((p) => p.layer.el));
  if (bars.size) {
    const scrolls = (el) => /auto|scroll/.test(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight + 1;
    const moved = [document.scrollingElement, ...[...document.body.querySelectorAll('*')].filter(scrolls)].map((el) => [el, el.scrollTop]);
    const scroll = (el, top) => el.scrollTo({ top, behavior: 'instant' });
    for (const [el] of moved) scroll(el, el.scrollHeight);
    for (const el of document.body.querySelectorAll('button, input:not([type="hidden"]), select, textarea, [role="button"]')) {
      if (!vis(el) || decor(el) || layerOf(el) || getComputedStyle(el).position === 'fixed') continue;
      const r = visibleRect(el);
      if (!r) continue;
      for (const bar of bars) {
        const over = painted.filter((p) => p.layer?.el === bar).map((p) => p.el.getBoundingClientRect());
        const areas = over.map((b) => Math.max(0, Math.min(r.right, b.right) - Math.max(r.left, b.left)) * Math.max(0, Math.min(r.bottom, b.bottom) - Math.max(r.top, b.top)));
        const area = Math.max(0, ...areas);
        const pair = { a: label(el), b: label(bar), area: Math.round(area) };
        const hides = area > 0.15 * r.width * r.height && isAbove({ el: bar }, el, r, bar.getBoundingClientRect());
        if (hides && out.overlaps.length < 20) out.overlaps.push(pair);
      }
    }
    for (const [el, top] of moved) scroll(el, top);
  }
  // Clipped text: by its own box, or cut off horizontally by a clipping ancestor (vertical cuts are
  // normal inside scroll areas).
  for (const p of painted) {
    if (!p.hasText) continue;
    const full = p.el.getBoundingClientRect();
    let scroller = false;
    for (let a = p.el.parentElement; a && a !== document.body; a = a.parentElement) if (/auto|scroll/.test(getComputedStyle(a).overflowX)) { scroller = true; break; }
    if (!scroller && full.width - p.r.width > 2 && p.cs.position !== 'fixed' && out.clipped.length < 20) {
      out.clipped.push({ el: label(p.el.closest('[data-dfw-id],[data-dfw-component]') || p.el), text: p.el.textContent.trim().slice(0, 40) });
      continue;
    }
    const cs = p.cs;
    const clipsX = /hidden|clip/.test(cs.overflowX) && p.el.scrollWidth > p.el.clientWidth + 1 && cs.textOverflow !== 'ellipsis';
    const clipsY = /hidden|clip/.test(cs.overflowY) && p.el.scrollHeight > p.el.clientHeight + 1 && cs.webkitLineClamp === 'none';
    if ((clipsX || clipsY) && out.clipped.length < 20) out.clipped.push({ el: label(p.el), text: p.el.textContent.trim().slice(0, 40) });
  }
  // Spill: a part of a boxed component that sticks out of the component's box (a grid track
  // wider than its card pushes the image and the price past the border). Positioned parts
  // (badges) and decorative layers may stick out on purpose; a part inside a scroll area is
  // measured as far as it shows.
  const paintedOf = new Map(painted.map((p) => [p.el, p]));
  const spilled = new Set();
  for (const p of painted) {
    if (/absolute|fixed/.test(p.cs.position) || decor(p.el) || !p.el.parentElement) continue;
    const root = p.el.parentElement.closest('[data-dfw-component]');
    const box = root && paintedOf.get(root);
    if (!box || !box.boxed || spilled.has(root)) continue;
    const past = Math.max(p.r.right - box.r.right, box.r.left - p.r.left, p.r.bottom - box.r.bottom, box.r.top - p.r.top);
    if (past > 1 && out.spill.length < 20) {
      spilled.add(root);
      out.spill.push({ el: label(root), c: root.getAttribute('data-dfw-component'), part: label(p.el), px: Math.round(past) });
    }
  }
  // Anchors must be fully visible in the first viewport.
  for (const el of document.querySelectorAll('[data-dfw-anchor]')) {
    if (!vis(el)) continue;
    const r = el.getBoundingClientRect();
    out.anchors.push({ name: el.getAttribute('data-dfw-anchor') || label(el), top: Math.round(r.top), bottom: Math.round(r.bottom), left: Math.round(r.left), right: Math.round(r.right), inView: r.top >= -1 && r.bottom <= vh + 1 && r.left >= -1 && r.right <= vw + 1 });
  }
  const mr = main.getBoundingClientRect();
  // A task page fits the viewport and gives its spare height a job (layout-patterns.md).
  const task = [...main.querySelectorAll('[data-dfw-component="page"]')].some((el) => el.getAttribute('data-dfw-variant') === 'task');
  out.content = { x: Math.max(0, mr.left), w: Math.min(vw, mr.right) - Math.max(0, mr.left), top: Math.max(0, mr.top + scrollY), docH: document.documentElement.scrollHeight, task };
  // Component signatures for cross-screen consistency.
  for (const el of document.querySelectorAll('[data-dfw-component]')) {
    if (!vis(el)) continue;
    const cs = getComputedStyle(el);
    out.components.push({ c: el.getAttribute('data-dfw-component'), v: el.getAttribute('data-dfw-variant') || '', s: el.getAttribute('data-dfw-size') || '', sig: [cs.fontSize, cs.fontWeight, cs.letterSpacing, cs.paddingTop, cs.paddingLeft, cs.borderTopLeftRadius].join(' ') });
  }
  // Touch targets: tappable controls under 44x44 at touch breakpoints. A checkbox/radio counts as its label;
  // links inside running text are exempt (WCAG 2.5.8 inline exception).
  out.small = [];
  if (opts.touch) {
    for (const el of document.querySelectorAll('a[href], button, input:not([type="hidden"]), select, textarea, summary, [role="button"], [role="link"], [role="tab"], [role="checkbox"], [role="radio"]')) {
      if (!vis(el) || el.closest('[aria-hidden="true"]')) continue;
      let box = el;
      if (/^(checkbox|radio)$/.test(el.type) && el.closest('label')) box = el.closest('label');
      const cs = getComputedStyle(box);
      if (el.tagName === 'A' && cs.display === 'inline' && [...el.parentElement.childNodes].some((n) => n !== el && n.nodeType === 3 && n.textContent.trim())) continue;
      const r = box.getBoundingClientRect();
      if ((r.width < 44 || r.height < 44) && out.small.length < 40) {
        const text = (el.getAttribute('aria-label') || el.textContent || el.value || '').trim().replace(/\s+/g, ' ').slice(0, 24);
        const own = el.getAttribute('data-dfw-id');
        out.small.push({ el: own || `${label(el.closest('[data-dfw-id],[data-dfw-component]') || el)}${text ? ` › ${text}` : ''}`, w: Math.round(r.width), h: Math.round(r.height) });
      }
    }
  }
  const firstBlock = main.querySelector('[data-dfw-id],[data-dfw-component]');
  out.contentLeft = firstBlock ? Math.round(firstBlock.getBoundingClientRect().left - mr.left) : null;
  return out;
}
