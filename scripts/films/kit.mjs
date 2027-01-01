// One film as an HTML page: scenes that follow the spoken lines, moves between two states, clips of
// the Studio with a camera, and captions. The page has no clock: seek(t) draws any moment, so that
// render.mjs can photograph it frame by frame.
/* global document, window */
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const LEAD = 0.7; // seconds before the first word
const CUT = 0.4; // a scene starts this long before its first word
const WIPE = 0.6;
const CAPTION_WORDS = 9;
const FONTS = 'https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:wght@600;700&family=JetBrains+Mono:wght@400;700&display=block';
export const EASE = {
  out: 'cubic-bezier(.16,1,.3,1)',
  both: 'cubic-bezier(.65,0,.25,1)',
  pop: 'cubic-bezier(.3,1.5,.5,1)',
  line: 'linear',
};
const WIPES = { up: 'inset(100% 0 0 0)', left: 'inset(0 0 0 100%)', right: 'inset(0 100% 0 0)', down: 'inset(0 0 100% 0)' };

export const escape = (text) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

/** A text whose addresses and options are never broken after a hyphen, a slash or a stop. */
const JOINER = '\u2060';
export const whole = (text) => escape(text).replace(/(?<=\S)[-/.?](?=\S)|-(?=-)/g, `$&${JOINER}`);

/** A line cut at its commas and stops, so that one caption stays short. */
export function captions(text) {
  const parts = [];
  for (const bit of text.match(/[^,:.?]+[,:.?]?\s*/g)) {
    const last = parts.at(-1);
    if (last && (last + bit).trim().split(/\s+/).length <= CAPTION_WORDS) parts[parts.length - 1] += bit;
    else parts.push(bit);
  }
  return parts.map((p) => p.trim());
}

export class Film {
  /**
   * @param {string} language
   * @param {Record<string, any[]>} lines the lines of each scene
   * @param {(scene: string, line: number) => number} length seconds of a recording
   * @param {string} footage the folder that footage.mjs wrote
   */
  constructor(language, lines, length, footage) {
    Object.assign(this, {
      language,
      footage,
      scenes: [],
      moves: [],
      clips: [],
      captions: [],
      sounds: [],
      cue: new Map(),
      starts: new Map(),
    });
    this.texts = JSON.parse(fs.readFileSync(path.join(footage, 'texts.json'), 'utf8'));
    let now = LEAD;
    for (const [scene, all] of Object.entries(lines)) {
      this.starts.set(scene, this.starts.size ? now - CUT : 0);
      all.forEach((line, i) => {
        const long = length(scene, i);
        this.cue.set(`${scene}-${i}`, { at: now, long });
        const parts = captions(line[language]);
        const letters = parts.join('').length;
        let from = now;
        for (const text of parts) {
          const until = from + (long * text.length) / letters;
          this.captions.push({ text: text.replace(/[,:]$/, ''), from, until: until + 0.25 });
          from = until;
        }
        now += long + line.pause;
      });
    }
    this.seconds = now;
    this.captions.forEach((c, i) => (c.until = Math.min(c.until, this.captions[i + 1]?.from ?? now)));
  }

  /** The words of this film's language. */
  say = (en, vi) => (this.language === 'vi' ? vi : en);

  /** A moment: this share of a line, and some seconds. */
  at = (scene, line, share = 0, more = 0) => {
    const { at, long } = this.cue.get(`${scene}-${line}`);
    return at + long * share + more;
  };

  image = (name) => pathToFileURL(path.join(this.footage, name)).href;

  /** Where an element was at a mark of a clip: its middle and its size, as shares of the picture. */
  place(clip, box) {
    const { boxes } = JSON.parse(fs.readFileSync(path.join(this.footage, clip, 'clip.json'), 'utf8'));
    if (!boxes[box]) throw new Error(`the clip ${clip} has no place ${box}`);
    const [x, y, width, height] = boxes[box];
    return { x: x + width / 2, y: y + height / 2, width, height };
  }

  /** A sound of the footage that is heard at a moment of the film. */
  hear(file, at) {
    this.sounds.push({ file: path.join(this.footage, file), at });
  }

  /** Move elements from one state to another; `from` and `to` are CSS properties. */
  move(what, at, seconds, from, to, easing = EASE.out) {
    this.moves.push({ what, at, seconds, from, to, easing });
  }

  rise(what, at, distance = 60) {
    this.move(what, at, 0.6, { opacity: 0, translate: `0 ${distance}px` }, { opacity: 1, translate: '0 0' });
  }

  pop(what, at, turned = 0) {
    this.move(what, at, 0.4, { scale: 0, rotate: `${turned - 12}deg` }, { scale: 1, rotate: `${turned}deg` }, EASE.pop);
  }

  /** A text that types itself, from `at` on for `seconds`. */
  typed(id, text, at, seconds) {
    const letters = [...text];
    letters.forEach((_, i) => {
      const from = at + (seconds * i) / letters.length;
      this.move(`#${id} i:nth-child(${i + 1})`, from, 0.01, { visibility: 'hidden' }, { visibility: 'visible' }, EASE.line);
    });
    return `<span class="type" id="${id}">${letters.map((c) => `<i>${escape(c)}${'-/.?'.includes(c) ? JOINER : ''}</i>`).join('')}</span>`;
  }

  /**
   * A clip of the Studio in a window. `times` maps moments of the film to moments of the clip (a
   * mark of the recording, and seconds after it); `camera` says at which moment to look at which
   * part: [at, x, y, width] as shares of the picture.
   */
  clip(id, name, times, camera, style = '') {
    const { frames, marks } = JSON.parse(fs.readFileSync(path.join(this.footage, name, 'clip.json'), 'utf8'));
    const map = times.map(([film, mark, more = 0]) => [film, marks[mark] + more]);
    this.clips.push({ id, map, frames: frames.map(([at, file]) => [at, this.image(`${name}/${file}`)]) });
    const look = ([, x, y, width]) => {
      const left = Math.min(Math.max(x - width / 2, 0), 1 - width);
      const top = Math.min(Math.max(y - width / 2, 0), 1 - width);
      return { transform: `scale(${1 / width}) translate(${-left * 100}%, ${-top * 100}%)` };
    };
    camera.forEach((now, i) => this.move(`#${id} .cam`, now[0], i ? 1 : 0.01, look(camera[Math.max(0, i - 1)]), look(now), EASE.both));
    return `<div class="window" id="${id}" style="${style}"><div class="cam"><img alt=""></div></div>`;
  }

  /** Add the next scene; it comes in from a side. */
  scene(name, html, { from = 'up', blue = false } = {}) {
    const start = this.starts.get(name);
    if (this.scenes.length) this.move(`#${name}`, start, WIPE, { clipPath: WIPES[from] }, { clipPath: 'inset(0 0 0 0)' }, EASE.both);
    this.scenes.push({ name, start, html: `<section id="${name}" class="${blue ? 'blue' : ''}">${html}</section>` });
  }

  html() {
    const scenes = this.scenes.map(({ name, start }, i) => ({ name, start, end: (this.scenes[i + 1]?.start ?? this.seconds) + WIPE }));
    const data = { scenes, moves: this.moves, clips: this.clips, captions: this.captions };
    const css = fs.readFileSync(new URL('page.css', import.meta.url), 'utf8');
    return `<!doctype html><html lang="${this.language}"><head><meta charset="utf-8"><link rel="stylesheet" href="${FONTS}"><style>${css}</style></head>
<body>${this.scenes.map((s) => s.html).join('\n')}<div id="captions"><span></span></div>
<script>(${player})(${JSON.stringify(data).replaceAll('<', '\\u003c')});</script></body></html>`;
  }
}

/** Runs in the page. */
function player({ scenes, moves, clips, captions }) {
  const seen = new Set();
  // The first move of a property also holds its first state before it starts; the later ones must not.
  const animations = [...moves]
    .sort((a, b) => a.at - b.at)
    .flatMap(({ what, at, seconds, from, to, easing }) => {
      const key = `${what} ${Object.keys(to)}`;
      const fill = seen.has(key) ? 'forwards' : 'both';
      seen.add(key);
      const found = [...document.querySelectorAll(what)];
      if (!found.length) throw new Error(`film: nothing is ${what}`);
      return found.map((e) => e.animate([from, to], { delay: at * 1000, duration: seconds * 1000, fill, easing }));
    });
  for (const a of animations) a.pause();
  const caption = document.querySelector('#captions span');
  const sections = scenes.map((s) => ({ ...s, element: document.getElementById(s.name) }));
  const inClip = (map, t) => {
    if (t <= map[0][0]) return map[0][1];
    for (let i = 1; i < map.length; i++) {
      const [[a, from], [b, to]] = [map[i - 1], map[i]];
      if (t < b) return from + ((to - from) * (t - a)) / (b - a);
    }
    return map.at(-1)[1];
  };
  // Every letter of the captions, so that no caption is drawn before its part of the font is there.
  const letters = captions.map((c) => c.text).join('');
  /** @type {any} */ (window).ready = Promise.all([document.fonts.load('600 44px "Bricolage Grotesque"', letters), document.fonts.ready]);
  window.seek = async (/** @type {number} */ t) => {
    for (const s of sections) s.element.style.display = t >= s.start && t < s.end ? '' : 'none';
    for (const a of animations) a.currentTime = t * 1000;
    const now = captions.find((c) => t >= c.from && t < c.until);
    caption.textContent = now?.text ?? '';
    caption.style.visibility = now ? 'visible' : 'hidden';
    for (const { id, map, frames } of clips) {
      const img = /** @type {HTMLImageElement} */ (document.querySelector(`#${id} img`));
      if (!img.offsetParent) continue;
      const at = inClip(map, t);
      const frame = frames.findLast((f) => f[0] <= at) ?? frames[0];
      if (img.src !== frame[1]) img.src = frame[1];
      await img.decode();
    }
  };
}
