// The scenes of the three films. A command and its output on the screen come from footage.mjs.
import { EASE, escape } from './kit.mjs';

const TICK =
  '<svg viewBox="0 0 58 58"><circle cx="29" cy="29" r="29" fill="#7ee0a5"/><path d="M16 30l9 9 17-19" fill="none" stroke="#101a3c" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
const POINTER =
  '<svg viewBox="0 0 24 24"><path d="M3 2l17 9-7.4 2L9 20z" fill="#e5484d" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>';
const REPOSITORY = 'github.com/tantm97/ai-frontend-design-workflow';
const PHONES = ['breads', 'pickup', 'confirmed', 'baking'];

const at = (left, top, more = '') => `left:${left}px;top:${top}px;${more}`;
const phone = (film, id, picture, left, top, width = 400) =>
  `<div class="phone" id="${id}" style="${at(left, top, `width:${width}px`)}"><img alt="" src="${film.image(`${picture}.png`)}"></div>`;
const tablet = (film, id, picture, left, top, width = 560) =>
  `<div class="tablet" id="${id}" style="${at(left, top, `width:${width}px`)}"><img alt="" src="${film.image(`${picture}.png`)}"></div>`;
const lock = (id, left, top, width = 120) =>
  `<svg class="lock" id="${id}" viewBox="0 0 80 96" style="${at(left, top, `width:${width}px`)}"><path d="M18 46V28a22 22 0 0 1 44 0v18" fill="none" stroke="#ffd166" stroke-width="11" stroke-linecap="round"/><rect x="6" y="42" width="68" height="50" rx="12" fill="#ffd166"/><circle cx="40" cy="67" r="8" fill="#101a3c"/></svg>`;
const key = (id, text, left, top) => `<div class="key" id="${id}" style="${at(left, top)}">${text}</div>`;
/** The first `count` lines of what a command printed. */
const lines = (text, count) => escape(text.split('\n').slice(0, count).join('\n'));

/** The shackle of a lock closes (or opens) at a moment. */
function shackle(film, id, moment, open = false) {
  const [up, shut] = [{ transform: 'translateY(-14px)' }, { transform: 'translateY(0)' }];
  film.move(`#${id} path`, moment, 0.3, open ? shut : up, open ? { transform: 'translateY(-14px) rotate(-24deg)' } : shut, EASE.pop);
}

/** The last picture: what to remember, and where to get it. */
function end(film, title, more) {
  film.scene(
    'end',
    `<h1 style="${at(160, 250, 'width:1600px;font-size:132px')}" id="end-title">${title}</h1>${more}<div class="mono" id="end-where" style="${at(164, 770, 'font-size:40px')}">${REPOSITORY}</div>`,
    { blue: true, from: 'left' },
  );
  film.rise('#end-where', film.at('end', 0, 1, 0.2));
}

export function overview(film) {
  const { say, texts } = film;
  const t = film.at;
  // The requirements: the real document of the example.
  film.scene(
    'brief',
    `<div class="paper" id="paper" style="${at(130, 50, 'width:880px;height:830px;padding-top:50px')}"><h3>Morning Loaf: order bread for tomorrow</h3>
     <p>Morning Loaf is a small bakery. People come early, and the bread they want is often gone. They want to order the evening before and pick it up in the morning.</p>
     <h4>Who uses it</h4><ul><li><b>Guests</b> order from a phone, mostly in the evening, in under a minute.</li><li><b>The baker</b> reads the list at four in the morning, on a tablet beside the oven, with flour on the hands.</li></ul>
     <h4>Rules</h4><ul><li>Orders for tomorrow close at 20:00.</li><li>A pick-up time takes ten orders.</li><li>At most six of one bread in an order.</li><li>A bread that is sold out stays on the list and says so.</li></ul></div>
     <h1 id="page1" style="${at(1090, 300, 'width:720px')}">${say('One page of requirements.', 'Một trang yêu cầu.')}</h1>
     <h1 id="what" style="${at(1090, 300, 'width:720px')}">${say('What should it look like?', 'Giao diện sẽ trông thế nào?')}</h1>`,
    { blue: true },
  );
  film.move('#paper', 0, 1.1, { translate: '0 1000px', rotate: '7deg' }, { translate: '0 0', rotate: '-2deg' });
  film.move('#paper', t('brief', 1), 6, { rotate: '-2deg' }, { rotate: '-3deg' }, EASE.line);
  film.rise('#page1', 1.2);
  film.move('#page1', t('brief', 1, 0.4), 0.25, { opacity: 1 }, { opacity: 0 });
  film.rise('#what', t('brief', 1, 0.5));

  // One line to the agent; then the questions that the document leaves open (from DESIGN.md of the example).
  const prompt = '/dfw Design this app. The requirements are in docs/prd.md';
  const rows = [
    [say('Brand?', 'Thương hiệu?'), say('The name, no logo yet. Warm and plain.', 'Có tên, chưa có logo. Ấm áp, mộc mạc.')],
    [
      say('Devices?', 'Thiết bị?'),
      say('A phone for guests, a tablet for the baker.', 'Khách dùng điện thoại, thợ bánh dùng máy tính bảng.'),
    ],
    [say('How much?', 'Nhiều cỡ nào?'), say('Five to nine breads a day, up to 90 orders.', 'Mỗi ngày 5 đến 9 loại bánh, tối đa 90 đơn.')],
  ];
  film.scene(
    'ask',
    `<div class="term" id="prompt" style="${at(140, 130, 'width:1640px;font-size:42px')}"><u>&gt;</u> <b>${film.typed('prompt-text', prompt, t('ask', 0, 0.1), 2.6)}</b></div>
     ${rows.map(([q, a], i) => `<div class="row" id="row${i}" style="${at(140, 360 + i * 165, 'width:1640px')}"><strong>${q}</strong><span>${a}</span></div>`).join('')}`,
    { from: 'left' },
  );
  rows.forEach((_, i) => film.rise(`#row${i}`, t('ask', 1, 0.12 + i * 0.3)));

  // Three directions, rendered by "dfw system options" and "dfw shoot --themes".
  film.scene(
    'directions',
    `${[0, 1, 2].map((i) => phone(film, `d${i}`, `direction-${i}`, [220, 760, 1300][i], 70, 400)).join('')}
     <div class="stamp" id="picked" style="${at(690, 720)}">${say('This one', 'Hướng này')}</div><div class="pointer" id="d-pointer" style="${at(960, 640)}">${POINTER}</div>`,
    { from: 'up', blue: true },
  );
  [0, 1, 2].forEach((i) => film.move(`#d${i}`, t('directions', 0, 0.1 + i * 0.22), 0.8, { translate: '0 1050px' }, { translate: '0 0' }));
  const pick = t('directions', 1, 0.6);
  film.move('#d-pointer', pick - 0.9, 0.8, { translate: '900px 500px' }, { translate: '-420px -120px' }, EASE.both);
  film.move('#d1', pick, 0.7, { translate: '0 0', opacity: 1 }, { translate: '900px 260px', opacity: 0 }, EASE.both);
  film.move('#d2', pick, 0.7, { translate: '0 0', opacity: 1 }, { translate: '700px 260px', opacity: 0 }, EASE.both);
  film.move('#d0', pick, 0.7, { translate: '0 0', rotate: '0deg' }, { translate: '540px 0', rotate: '-2deg' }, EASE.both);
  film.move('#d-pointer', pick, 0.4, { opacity: 1 }, { opacity: 0 });
  film.pop('#picked', pick + 0.45, -4);

  // The Design System page of the Studio.
  const read = t('system', 0, 0, -0.3);
  const seen = t('system', 1, 0.85);
  const mid = 0.478;
  film.scene(
    'system',
    `${film.clip(
      'system-clip',
      'tour',
      [
        [read, 'system', 0.4],
        [seen, 'system', 9.2],
      ],
      [
        [read, 0.5, 0.5, 1],
        [read + 0.5, mid, 0.55, 0.62],
      ],
    )}
     <div class="stamp" id="ds" style="${at(1230, 760)}">${say('Approved', 'Đã duyệt')}</div>`,
    { from: 'right' },
  );
  film.pop('#ds', t('system', 1, 0.9), -4);

  // Every screen: the page of the guests, then the page of the baker.
  const go = t('screens', 0, 0, -0.3);
  const baker = t('screens', 0, 0.62);
  film.scene(
    'screens',
    film.clip(
      'screens-clip',
      'tour',
      [
        [go, 'order', 2.4],
        [baker - 0.2, 'order', 5],
        [baker, 'bakery', 0.2],
        [baker + 2.6, 'bakery', 3],
      ],
      [
        [go, 0.5, 0.5, 1],
        [go + 1.2, 0.478, 0.44, 0.56],
        [t('screens', 1, 0.2), 0.49, 0.74, 0.42],
      ],
    ),
    { from: 'up' },
  );

  // The checks. The output is the first line of each command.
  const [counts, tools] = texts.check.split('\n')[0].split(' Tools: ');
  const checks = [say('Contrast', 'Độ tương phản'), say('Overlaps', 'Chỗ chồng nhau'), say('Missing states', 'Trạng thái còn thiếu')];
  film.scene(
    'check',
    `<div class="term" id="check-term" style="${at(130, 110, 'width:1160px;height:390px')}"><div><u>$</u> <b>${film.typed('check-command', 'dfw check --states', t('check', 0, 0.02), 0.9)}</b></div><div id="check-out"><s>${escape(counts)}</s>\n${escape(tools.replaceAll(', ', '  '))}</div><div id="layout-line"><u>$</u> <b>${film.typed('layout-command', 'dfw layout check --states --no-system', t('check', 0, 0.42), 0.8)}</b></div><div id="layout-out"><s>${lines(texts.layout, 1)}</s></div></div>
     ${checks.map((c, i) => `<div class="tick" id="tick${i}" style="${at(150, 560 + i * 115)}">${TICK}<span>${c}</span></div>`).join('')}
     ${phone(film, 'scanned', 'breads', 1370, 80, 410)}<div id="scan" style="${at(1340, 80, 'width:470px;height:10px;border-radius:5px;background:#ffd166;box-shadow:0 0 50px 16px rgba(255,209,102,.55)')}"></div>`,
    { blue: true, from: 'left' },
  );
  film.move('#layout-line', t('check', 0, 0.4), 0.1, { opacity: 0 }, { opacity: 1 });
  film.move('#layout-out', t('check', 0, 0.42, 1.2), 0.1, { opacity: 0 }, { opacity: 1 });
  film.move('#check-out', t('check', 0, 0.3), 0.2, { opacity: 0 }, { opacity: 1 });
  [0.36, 0.58, 0.8].forEach((share, i) => film.rise(`#tick${i}`, t('check', 0, share), 30));
  film.move('#scan', t('check', 0), 2.4, { translate: '0 0' }, { translate: '0 830px' }, EASE.both);
  film.move('#scan', t('check', 0) + 2.5, 2.4, { translate: '0 830px' }, { translate: '0 0' }, EASE.both);

  // The approval locks the design.
  film.scene(
    'approve',
    `<div class="term" style="${at(130, 60, 'width:1660px')}"><div><u>$</u> <b>${film.typed('approve-command', 'dfw approve G2 --note "Four screens, phone and tablet"', t('approve', 0, 0, -0.1), 1.2)}</b></div><div id="approve-out"><s>${lines(texts.approve, 1)}</s></div></div>
     ${PHONES.map((p, i) => phone(film, `a${i}`, p, 270 + i * 360, 270, 300)).join('')}${lock('big-lock', 830, 430, 260)}`,
    { from: 'up' },
  );
  film.move('#approve-out', t('approve', 0, 0.75), 0.1, { opacity: 0 }, { opacity: 1 });
  PHONES.forEach((_, i) => {
    film.move(`#a${i}`, t('approve', 0, 0.75), 0.8, { translate: '0 0' }, { translate: `${(1.5 - i) * 120}px 0` }, EASE.both);
  });
  film.move('#big-lock', t('approve', 0, 0.7), 0.5, { translate: '0 -760px' }, { translate: '0 0' }, EASE.pop);
  shackle(film, 'big-lock', t('approve', 0, 1, 0.1));
  film.move('#big-lock', t('approve', 1, 0.5), 0.35, { rotate: '0deg' }, { rotate: '-7deg' }, EASE.pop);
  film.move('#big-lock', t('approve', 1, 0.5, 0.35), 0.35, { rotate: '-7deg' }, { rotate: '0deg' }, EASE.pop);

  const road = [
    say('Requirements', 'Yêu cầu'),
    say('Direction', 'Hướng'),
    say('Design system', 'Hệ thống thiết kế'),
    say('Screens', 'Màn hình'),
    say('Locked', 'Khoá'),
    say('Your code', 'Mã của bạn'),
  ];
  const stacks = ['React', 'Vue', 'Svelte', 'Angular', 'HTML'];
  end(
    film,
    `<span id="e0">${say('Design first.', 'Thiết kế trước.')}</span><br><span id="e1">${say('Then code.', 'Viết mã sau.')}</span>`,
    `<div id="stacks" style="${at(160, 330, 'display:flex;gap:26px')}">${stacks.map((s, i) => `<h2 id="s${i}">${s}</h2>`).join('')}</div>
     <div class="road" style="${at(160, 110)}">${road.map((r, i) => `${i ? `<i id="r${i}-line"></i>` : ''}<span id="r${i}" class="${i === 5 ? 'now' : ''}">${r}</span>`).join('')}</div>`,
  );
  road.forEach((_, i) => {
    film.move(`#r${i}`, t('end', 0, i * 0.12), 0.4, { opacity: 0, scale: 0.7 }, { opacity: 1, scale: 1 }, EASE.pop);
    if (i) film.move(`#r${i}-line`, t('end', 0, i * 0.12, -0.1), 0.2, { scale: '0 1' }, { scale: '1 1' });
  });
  stacks.forEach((_, i) => film.rise(`#s${i}`, t('end', 0, 0.45 + i * 0.1), 30));
  film.move('#stacks', t('end', 1, 0, -0.25), 0.2, { opacity: 1 }, { opacity: 0 });
  for (const [i, share] of [
    [0, 0],
    [1, 0.55],
  ])
    film.move(`#e${i}`, t('end', 1, share), 0.3, { opacity: 0 }, { opacity: 1 });
  return t('directions', 0, 1);
}

export function studio(film) {
  const t = film.at;
  const { say } = film;
  const clip = (name, times, camera) => film.clip(`${name}-clip`, 'review', times, camera);

  const first = t('canvas', 0, 0, -0.5);
  film.scene(
    'canvas',
    clip(
      'canvas',
      [
        [0, 'canvas'],
        [t('canvas', 0, 0.4), 'canvas', 0.1],
        [t('canvas', 1, 1), 'canvas', 5],
      ],
      [
        [0, 0.5, 0.5, 1],
        [first + 0.6, 0.5, 0.5, 0.8],
        [t('canvas', 1), 0.5, 0.5, 1],
      ],
    ),
  );

  const p = t('play', 0, 0.1);
  film.scene(
    'play',
    clip(
      'play',
      [
        [p - 0.5, 'play', 0.2],
        [p + 0.3, 'playing'],
        [t('play', 0, 1, 1.6), 'played'],
      ],
      [
        [p, 0.5, 0.5, 1],
        [p + 0.6, 0.5, 0.52, 0.86],
      ],
    ) + key('p-key', 'P', 24, 420),
    { from: 'left' },
  );
  film.pop('#p-key', p, -4);

  const i0 = t('inspect', 0);
  film.scene(
    'inspect',
    clip(
      'inspect',
      [
        [i0 - 0.4, 'inspect'],
        [i0 + 0.9, 'inspected'],
        [t('inspect', 0, 1), 'inspected', 2],
      ],
      [
        [i0, 0.5, 0.5, 1],
        [t('inspect', 0, 0.3), 0.8, 0.72, 0.5],
        [t('inspect', 0, 0.68), 0.82, 0.8, 0.4],
      ],
    ),
    { from: 'up' },
  );

  const e = t('edit', 0, 0.45);
  film.scene(
    'edit',
    clip(
      'edit',
      [
        [t('edit', 0), 'edit'],
        [t('edit', 0, 1, 1.3), 'edited'],
        [t('edit', 1, 0.8), 'edited', 1.2],
      ],
      [
        [t('edit', 0, 0, -0.3), 0.5, 0.5, 1],
        [t('edit', 0, 0.05), 0.48, 0.25, 0.42],
        [t('edit', 1, 0), 0.5, 0.72, 0.52],
      ],
    ) + key('e-key', '2×', 24, 420),
    { from: 'right' },
  );
  film.pop('#e-key', e, -4);

  const c = t('comment', 0);
  const send = t('comment', 1);
  film.scene(
    'comment',
    clip(
      'comment',
      [
        [c, 'comment', 0.05],
        [t('comment', 0, 0.7), 'writing'],
        [send - 0.5, 'send'],
        [send + 0.7, 'sent'],
        [send + 2.2, 'sent', 1],
      ],
      [
        [c - 0.3, 0.5, 0.5, 1],
        [t('comment', 0, 0.4), 0.6, 0.76, 0.5],
        [send - 0.6, 0.76, 0.28, 0.5],
      ],
    ) + key('c-key', 'C', 24, 420),
    { from: 'up' },
  );
  film.pop('#c-key', t('comment', 0, 0.45), -4);

  const a = t('answer', 0);
  const changed = t('answer', 1, 0.45);
  film.scene(
    'answer',
    clip(
      'answer',
      [
        [a - 0.4, 'working', -0.4],
        [t('answer', 0, 0.8), 'working', 1.2],
        [changed, 'changed', -0.1],
        [t('answer', 1, 1, 0.9), 'changed', 1.6],
      ],
      [
        [a - 0.4, 0.76, 0.28, 0.5],
        [t('answer', 0, 0.75), 0.48, 0.76, 0.42],
      ],
    ),
    { from: 'left' },
  );

  const v = t('verify', 0);
  film.scene(
    'verify',
    clip(
      'verify',
      [
        [v - 0.4, 'fixed', -0.2],
        [v + 1.2, 'answered', -0.8],
        [t('verify', 0, 0.8), 'answered', 0.6],
        [t('verify', 0, 1, 0.8), 'end', -0.6],
      ],
      [
        [v - 0.4, 0.5, 0.5, 1],
        [v + 0.6, 0.8, 0.32, 0.44],
      ],
    ),
    { from: 'up' },
  );

  const words = [say('Look.', 'Nhìn.'), say('Click.', 'Bấm.'), say('Say it.', 'Nói ra.')];
  end(film, words.map((w, i) => `<span id="w${i}">${w}</span>`).join('<br>'), phone(film, 'end-phone', 'breads', 1400, 80, 390));
  words.forEach((_, i) => film.move(`#w${i}`, t('end', 0, i * 0.16), 0.25, { opacity: 0 }, { opacity: 1 }));
  film.move('#end-phone', t('end', 0, 0, -0.2), 0.9, { translate: '0 1000px', rotate: '12deg' }, { translate: '0 0', rotate: '4deg' });
  return t('inspect', 0, 0.62);
}

export function after(film) {
  const t = film.at;
  const { say, texts } = film;
  const command = (id, text, moment, seconds) => `<div><u>$</u> <b>${film.typed(id, text, moment, seconds)}</b></div>`;

  // What the hook answers to an edit of the approved screen.
  film.scene(
    'locked',
    `<div class="term" style="${at(130, 240, 'width:1110px;height:450px;font-size:34px')}"><div id="try"><u>●</u> <b>Edit</b>(design/screens/pickup/a.html)</div>\n<div id="refused"><em>${escape(texts.refused)}</em></div></div>
     ${phone(film, 'locked-phone', 'pickup', 1340, 70, 410)}${lock('l', 1470, 330, 160)}`,
    { blue: true },
  );
  film.move('#locked-phone', 0, 0.9, { translate: '0 900px' }, { translate: '0 0' });
  film.pop('#l', t('locked', 0, 0.1));
  shackle(film, 'l', t('locked', 0, 0.35));
  film.rise('#try', t('locked', 0, 0.6), 20);
  film.move('#refused', t('locked', 1, 0.05), 0.15, { opacity: 0 }, { opacity: 1 });
  film.move('#l', t('locked', 1, 0.05), 0.3, { rotate: '0deg' }, { rotate: '-9deg' }, EASE.pop);
  film.move('#l', t('locked', 1, 0.05, 0.3), 0.3, { rotate: '-9deg' }, { rotate: '0deg' }, EASE.pop);

  // One of four screens opens.
  const open = t('reopen', 1, 0.25);
  film.scene(
    'reopen',
    `<div class="term" style="${at(130, 50, 'width:1660px;font-size:32px')}">${command('reopen-command', 'dfw reopen --screens pickup --reason "Guests want to come later"', t('reopen', 0, 0.55), 1.6)}<div id="reopen-out"><s>${escape(texts.reopen.split('\n')[1])}</s></div></div>
     ${PHONES.map((p, i) => phone(film, `o${i}`, p, 200 + i * 400, 280, 310) + lock(`ol${i}`, 315 + i * 400, 500, 100)).join('')}`,
    { from: 'left' },
  );
  film.move('#reopen-out', open, 0.1, { opacity: 0 }, { opacity: 1 });
  shackle(film, 'ol1', open, true);
  film.move('#ol1', open + 0.5, 0.4, { opacity: 1 }, { opacity: 0 });
  film.move('#o1', open + 0.2, 0.6, { translate: '0 0', scale: 1 }, { translate: '0 -14px', scale: 1.1 }, EASE.both);
  for (const i of [0, 2, 3]) film.move(`#o${i}`, open + 0.2, 0.6, { filter: 'brightness(1)' }, { filter: 'brightness(.55)' }, EASE.both);

  // The new times, and what the change log says.
  const log = texts.changes
    .slice(texts.changes.indexOf('## v2 approved'))
    .trim()
    .replace(/, \d{4}-\S+/, '');
  film.scene(
    'change',
    `${phone(film, 'before', 'pickup', 220, 60, 420)}${phone(film, 'later', 'pickup-later', 220, 60, 420)}<div class="ring" id="new-times" style="${at(228, 497, 'width:404px;height:102px')}"></div>
     <div class="term" id="log" style="${at(780, 130, 'width:1010px;font-size:34px')}"><u>design/CHANGELOG.md</u>\n\n${escape(log)}</div>
     <div class="stamp" id="second" style="${at(1400, 720)}">${say('v2 approved', 'Đã duyệt v2')}</div>`,
    { from: 'up' },
  );
  film.move('#later', t('change', 0, 0.12), 0.5, { clipPath: 'inset(0 0 100% 0)' }, { clipPath: 'inset(0 0 0 0)' }, EASE.both);
  film.pop('#new-times', t('change', 0, 0.35));
  film.pop('#second', t('change', 0, 0.85), -4);
  film.rise('#log', t('change', 1, 0.05));

  // The app that somebody built, and the command that compares it.
  const shot = t('app', 1, 0.5);
  const typing = t('app', 1, 0, -1.4);
  film.scene(
    'app',
    `<div class="window" id="app" style="${at(130, 60, 'width:660px;height:880px')}"><div style="height:58px;background:#cfd6ee;color:#101a3c;font:600 26px/58px 'JetBrains Mono',monospace;padding-left:28px">localhost:3000</div><img alt="" style="width:100%;display:block" src="${film.image('verify-app.png')}"></div>
     <div class="term" style="${at(850, 230, 'width:960px;height:400px;font-size:29px')}">${command('verify-command', 'dfw verify --screens breads \\', typing, 0.8)}<div><b>${film.typed('verify-more', '  --url http://localhost:3000', typing + 0.8, 0.7)}</b></div>\n<div id="verify-out">${lines(texts.verify, 1)}\n<s>${escape(texts.verify.split('\n').find((l) => l.includes('tablet:')))}</s></div></div>
     <div id="flash" style="inset:0;background:#fff"></div>`,
    { blue: true, from: 'right' },
  );
  film.move('#app', t('app', 0, 0, -0.3), 0.9, { translate: '0 950px' }, { translate: '0 0' });
  film.move('#flash', shot, 0.12, { opacity: 0 }, { opacity: 0.9 }, EASE.line);
  film.move('#flash', shot + 0.12, 0.4, { opacity: 0.9 }, { opacity: 0 }, EASE.line);
  film.move('#verify-out', shot + 0.5, 0.1, { opacity: 0 }, { opacity: 1 });

  // The three pictures of "dfw verify", then the place that differs.
  const names = [say('Design', 'Thiết kế'), say('App', 'Ứng dụng'), say('What differs', 'Chỗ khác nhau')];
  const missing = t('compare', 1, 0);
  film.scene(
    'compare',
    `<div id="three" style="inset:0;transform-origin:0 0">${['design', 'app', 'diff'].map((k, i) => tablet(film, `v${i}`, `verify-${k}`, 60 + i * 620, 130)).join('')}
     ${names.map((n, i) => `<div class="tag" id="n${i}" style="${at(60 + i * 620, 50)}">${n}</div>`).join('')}
     <div class="ring" id="red" style="${at(1318, 526, 'width:262px;height:128px')}"></div><div class="ring" id="gap" style="${at(698, 526, 'width:262px;height:128px;border-style:dashed')}"></div></div>`,
    { from: 'up' },
  );
  [0, 0.33, 0.66].forEach((share, i) => {
    film.move(`#v${i}`, t('compare', 0, share), 0.6, { translate: '0 950px' }, { translate: '0 0' });
    film.move(`#n${i}`, t('compare', 0, share, 0.2), 0.3, { opacity: 0 }, { opacity: 1 });
  });
  film.pop('#red', t('compare', 0, 0.95));
  film.move(
    '#three',
    missing - 0.1,
    1.1,
    { transform: 'translate(0,0) scale(1)' },
    { transform: 'translate(-880px,-560px) scale(1.65)' },
    EASE.both,
  );
  film.pop('#gap', missing + 0.8);

  // Two ways out, and dfw takes neither by itself.
  const ways = [
    [
      say('Mend the app', 'Sửa ứng dụng'),
      say('The design is right. The bread belongs on the list.', 'Thiết kế đúng. Loại bánh đó phải có trong danh sách.'),
    ],
    [
      say('Change the design', 'Đổi thiết kế'),
      say('The app is right. Open this screen, and approve it again.', 'Ứng dụng đúng. Mở lại màn hình này, rồi duyệt lại.'),
    ],
  ];
  film.scene(
    'decide',
    `${tablet(film, 'd-diff', 'verify-diff', 765, 30, 390)}${ways.map(([title, text], i) => `<div class="choice" id="way${i}" style="${at(130 + i * 880, 600)}"><h2>${title}</h2><p>${text}</p></div>`).join('')}`,
    { blue: true, from: 'left' },
  );
  film.move('#way0', t('decide', 0, 0.52), 0.6, { translate: '-1000px 0' }, { translate: '0 0' });
  film.move('#way1', t('decide', 0, 0.76), 0.6, { translate: '1000px 0' }, { translate: '0 0' });

  end(
    film,
    `<span id="stays">${say('Approved<br>stays approved.', 'Đã duyệt<br>là giữ nguyên.')}</span>`,
    lock('end-lock', 1420, 260, 300),
  );
  film.rise('#stays', t('end', 0, 0, -0.1));
  film.pop('#end-lock', t('end', 0, 0.2));
  shackle(film, 'end-lock', t('end', 0, 0.6));
  return t('compare', 0, 1, 0.3);
}
