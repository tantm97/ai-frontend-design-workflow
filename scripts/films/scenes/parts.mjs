// What the scenes of the films share: phones and locks, the windows of a terminal and of Claude Code,
// and the last picture with the commands. What a command prints comes from footage.mjs.
import { EASE, escape, whole } from '../kit.mjs';

export const TICK =
  '<svg viewBox="0 0 58 58"><circle cx="29" cy="29" r="29" fill="#7ee0a5"/><path d="M16 30l9 9 17-19" fill="none" stroke="#101a3c" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
export const POINTER =
  '<svg viewBox="0 0 24 24"><path d="M3 2l17 9-7.4 2L9 20z" fill="#e5484d" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>';
const REPOSITORY = 'github.com/tantm97/ai-frontend-design-workflow';
/** What the user types when the idea and its look are chosen. */
export const direction = ({ say }) =>
  say('The shelf, in Warm craft. I approve the direction.', 'Mình chọn Cái kệ, kiểu Warm craft. Mình duyệt hướng này.');
export const PHONES = ['breads', 'pickup', 'confirmed', 'baking'];

export const at = (left, top, more = '') => `left:${left}px;top:${top}px;${more}`;
export const phone = (film, id, picture, left, top, width = 400) =>
  `<div class="phone" id="${id}" style="${at(left, top, `width:${width}px`)}"><img alt="" src="${film.image(`${picture}.png`)}"></div>`;
export const tablet = (film, id, picture, left, top, width = 560) =>
  `<div class="tablet" id="${id}" style="${at(left, top, `width:${width}px`)}"><img alt="" src="${film.image(`${picture}.png`)}"></div>`;
export const lock = (id, left, top, width = 120) =>
  `<svg class="lock" id="${id}" viewBox="0 0 80 96" style="${at(left, top, `width:${width}px`)}"><path d="M18 46V28a22 22 0 0 1 44 0v18" fill="none" stroke="#ffd166" stroke-width="11" stroke-linecap="round"/><rect x="6" y="42" width="68" height="50" rx="12" fill="#ffd166"/><circle cx="40" cy="67" r="8" fill="#101a3c"/></svg>`;
export const key = (id, text, left, top) => `<div class="key" id="${id}" style="${at(left, top)}">${text}</div>`;
/** The first `count` lines of what a command printed. */
export const lines = (text, count) => escape(text.split('\n').slice(0, count).join('\n'));

/** The shackle of a lock closes (or opens) at a moment. */
export function shackle(film, id, moment, open = false) {
  const [up, shut] = [{ transform: 'translateY(-14px)' }, { transform: 'translateY(0)' }];
  film.move(`#${id} path`, moment, 0.3, open ? shut : up, open ? { transform: 'translateY(-14px) rotate(-24deg)' } : shut, EASE.pop);
}

const NAMES = { terminal: 'Terminal', claude: 'Claude Code', browser: 'Browser' };
/** Where something is typed or opened. */
export const where = (film, kind) =>
  `<span class="where ${kind}">${kind === 'browser' ? film.say('Browser', 'Trình duyệt') : NAMES[kind]}</span>`;

/** A window with the name of the program in its bar, and the folder that it is in. */
export const panel = (film, id, kind, style, body, folder = '~/morning-loaf') =>
  `<div class="panel" id="${id}" style="${style}"><div class="bar">${where(film, kind)}<span>${folder}</span></div><div class="term">${body}</div></div>`;

/** A line that types itself after a prompt; the prompt comes with it. */
function typing(film, sign, id, text, moment, seconds) {
  film.move(`#${id}-line`, moment - 0.15, 0.05, { opacity: 0 }, { opacity: 1 }, EASE.line);
  return `<div id="${id}-line"><u>${sign}</u> <b>${film.typed(id, text, moment, seconds)}</b></div>`;
}
/** A command in a shell. */
export const command = (film, ...line) => typing(film, '$', ...line);
/** What the user types to Claude Code. */
export const said = (film, ...line) => typing(film, '&gt;', ...line);

/** What is printed at a moment; `html` is already escaped. */
export function printed(film, id, html, moment) {
  film.move(`#${id}`, moment, 0.1, { opacity: 0 }, { opacity: 1 }, EASE.line);
  return `<div id="${id}">${html}</div>`;
}

/** The question of Claude Code before a command that records a decision; at `yes` the user answers. */
export function question(film, id, text, moment, yes) {
  film.move(`#${id}`, moment, 0.3, { opacity: 0, translate: '0 20px' }, { opacity: 1, translate: '0 0' });
  film.move(`#${id}-yes`, yes, 0.2, { background: 'rgba(126,224,165,0)' }, { background: 'rgba(126,224,165,.32)' }, EASE.line);
  return `<div class="question" id="${id}">${whole(text)}\n\nDo you want to proceed?\n<b id="${id}-yes">❯ 1. Yes </b>\n  2. No</div>`;
}

/** A list that a control opens, in the place of the one that the system draws: it is in no picture of a page. */
export const menu = (id, options, left, top, chosen) =>
  `<div class="menu" id="${id}" style="${at(left, top)}">${options.map((o) => `<div class="${o === chosen ? 'on' : ''}">${escape(o)}</div>`).join('')}</div>`;

/** A number and what this part of the film is about, above everything else. */
export const step = (number, text) => `<div class="step"><b>${number}</b>${text}</div>`;

/** The first picture: what the film is for. */
export function title(film, name, text, note, pictures) {
  film.scene(
    name,
    `<h1 id="${name}-title" style="${at(130, 190, 'width:900px;font-size:92px')}">${text}</h1>
     <div id="${name}-note" class="note" style="${at(134, 640, 'width:860px')}">${note}</div>
     ${pictures.map((p, i) => phone(film, `${name}-p${i}`, p, 1090 + i * 250, 90 + i * 70, 380)).join('')}`,
    { blue: true },
  );
  pictures.forEach((_, i) =>
    film.move(
      `#${name}-p${i}`,
      0.1 + i * 0.25,
      1,
      { translate: '0 1050px', rotate: '9deg' },
      { translate: '0 0', rotate: `${i * 4 - 3}deg` },
    ),
  );
  film.move(`#${name}-title`, 0, 0.7, { translate: '-60px 0', opacity: 0.2 }, { translate: '0 0', opacity: 1 });
}

/**
 * The last picture: everything to type, in order, and where to read on. `rows` are [kind, text];
 * `closing` is the last thing that is said, when the film has a line for it; `size` is that of the letters.
 */
export function end(film, rows, readOn, closing, size = 29) {
  const { say } = film;
  const name = 'end';
  const start = film.at(name, 0, 0, -0.2);
  const heading = say('Everything, in order', 'Tất cả, theo thứ tự');
  film.scene(
    name,
    `<h2 id="end-heading" style="${at(74, 44, 'font-size:64px')}">${heading}</h2>${closing ? `<h2 id="end-closing" style="${at(74, 44, 'font-size:64px')}">${closing}</h2>` : ''}
     <div class="card" style="${at(70, 146, `width:1780px;font-size:${size}px`)}">${rows
       .map(([kind, text], i) => `<div id="end-${i}">${kind.startsWith('<') ? kind : where(film, kind)}<code>${whole(text)}</code></div>`)
       .join('')}</div>
     <div class="mono" id="end-where" style="${at(74, 878, 'font-size:32px')}">${say('Read on', 'Đọc tiếp')}: ${REPOSITORY} · ${readOn}</div>`,
    { blue: true, from: 'left' },
  );
  rows.forEach((_, i) => film.rise(`#end-${i}`, start + 0.3 + i * 0.18, 24));
  film.rise('#end-where', start + 0.5 + rows.length * 0.18, 20);
  if (!closing) return;
  const last = film.at(name, 1, 0, -0.1);
  film.move('#end-heading', last, 0.2, { opacity: 1 }, { opacity: 0 });
  film.move('#end-closing', last + 0.1, 0.3, { opacity: 0 }, { opacity: 1 });
}
