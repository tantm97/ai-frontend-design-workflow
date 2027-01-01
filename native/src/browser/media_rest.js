async () => {
  // The longest a film may take to show its first frame again.
  const PATIENCE = 2000;
  const once = (el, type) =>
    new Promise((done) => {
      el.addEventListener(type, done, { once: true });
      el.addEventListener('error', done, { once: true });
      setTimeout(done, PATIENCE);
    });
  const shown = async (src) => {
    const picture = new Image();
    picture.src = src;
    await Promise.race([picture.decode().catch(() => {}), new Promise((done) => setTimeout(done, PATIENCE))]);
  };
  const NO_SOURCE = HTMLMediaElement.NETWORK_NO_SOURCE;
  const atStart = async (el) => {
    el.autoplay = false;
    el.pause();
    const named = el.currentSrc || el.getAttribute('src') || el.querySelector('source');
    if (!named || el.error || el.networkState === NO_SOURCE) return;
    const isFilm = el.localName === 'video';
    // Loaded anew, a film shows its poster again, and its first frame has the same colours each time
    // (after a seek they can differ by one step).
    if (isFilm && (el.played.length || el.currentTime > 0)) {
      if (!el.poster && el.preload === 'none') el.preload = 'auto';
      el.load();
    } else if (el.currentTime > 0) el.currentTime = 0;
    if (isFilm && el.poster) await shown(el.poster);
    if (el.preload === 'none') return;
    // Before its length and its size are known, a film is laid out in another way and its controls
    // show that they wait; one without a poster has its first frame a little later.
    if (isFilm && !el.poster && el.readyState < 2) await once(el, 'loadeddata');
    else if (el.readyState < 1) await once(el, 'loadedmetadata');
  };
  // The switch that holds picture files still (launch.rs) also keeps the clock of an <svg> in the page
  // from starting. Its animations then change nothing, so what each leaves behind is written here:
  // one that stays, its last value; one that runs for ever, its first.
  const REACHED = /^\s*([+-]?[\d.:]+(h|min|s|ms)?|[\w-]+\.(begin|end)([+-][\d.]+(h|min|s|ms)?)?)\s*$/;
  const leave = (el) => {
    const begins = (el.getAttribute('begin') || '0').split(';').some((b) => REACHED.test(b));
    const name = el.getAttribute('attributeName');
    const target = el.targetElement;
    if (!begins || !name || !target) return;
    const values = (el.getAttribute('values') || '').split(';').filter((v) => v.trim());
    const endless = [el.getAttribute('repeatCount'), el.getAttribute('repeatDur')].includes('indefinite');
    const stays = el.getAttribute('fill') === 'freeze' || (el.localName === 'set' && !/\d/.test(el.getAttribute('dur') || ''));
    let value = null;
    if (endless) value = el.getAttribute('from') ?? values[0];
    else if (stays) value = el.getAttribute('to') ?? values.at(-1);
    if (value == null) return;
    value = value.trim();
    if (el.localName === 'animateTransform') value = `${el.getAttribute('type') || 'translate'}(${value})`;
    if (target.style.getPropertyValue(name)) target.style.setProperty(name, value);
    else target.setAttribute(name, value);
  };
  // SMIL: where what ends has ended, and everything else at the same moment each time.
  const svgAtEnd = (svg) => {
    if (svg.ownerSVGElement || !svg.pauseAnimations) return;
    const moving = [...svg.querySelectorAll('animate, animateTransform, animateMotion, set')];
    if (!moving.length) return;
    const end = (el) => {
      try {
        const length = el.getSimpleDuration();
        const times = el.getAttribute('repeatCount') || '1';
        const all = el.getStartTime() + length * (Number(times) || 0);
        return Number.isFinite(all) ? all : 0;
      } catch {
        return 0; // never begins, or has no length
      }
    };
    svg.pauseAnimations();
    svg.setCurrentTime(Math.max(0.001, ...moving.map(end)));
    if (svg.getCurrentTime() === 0) moving.forEach(leave);
  };
  const waits = [];
  const controlled = [];
  const walk = (root) => {
    for (const el of root.querySelectorAll('*')) {
      if (el.shadowRoot) walk(el.shadowRoot);
      if (el instanceof HTMLMediaElement) waits.push(atStart(el));
      if (el instanceof HTMLMediaElement && el.controls) controlled.push(el);
      else if (el.localName === 'svg') svgAtEnd(el);
    }
  };
  walk(document);
  if (!waits.length) return;
  await Promise.all(waits);
  // The browser's own controls follow in the next frames, and finish a turn of their loading
  // ring or a fade first, which no script can end: made anew, they have none.
  const frame = () => new Promise((done) => { requestAnimationFrame(done); setTimeout(done, 100); });
  for (const el of controlled) el.controls = false;
  for (let i = 0; i < 2; i++) await frame();
  for (const el of controlled) el.controls = true;
  for (let i = 0; i < 2; i++) await frame();
}
