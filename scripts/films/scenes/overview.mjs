// From a page of requirements to approved screens: what the user types at each step.
import { EASE, escape, whole } from '../kit.mjs';
import {
  at,
  command,
  direction,
  end,
  lines,
  lock,
  panel,
  phone,
  PHONES,
  POINTER,
  printed,
  question,
  said,
  shackle,
  step,
  TICK,
  title,
} from './parts.mjs';
import { prompt } from './start.mjs';

/** What the user types at the gates. */
const answers = ({ say }) => ({
  direction: direction({ say }),
  system: say('The design system is good. I approve it.', 'Hệ thống thiết kế ổn rồi. Mình duyệt.'),
  screens: say('The four screens are good. I approve them.', 'Bốn màn hình đều ổn. Mình duyệt.'),
  handoff: say('Write the handoff.', 'Viết bản bàn giao đi.'),
});

/** What the user types to approve, the question of Claude Code, and what lies beside it. */
function decision(film, scene, number, heading, words, run, asked, beside, link) {
  const t = film.at;
  const typing = t(scene, 0, 0.04);
  const width = beside ? 1220 : 1660;
  film.scene(
    scene,
    `${step(number, heading)}${link ? `<div class="tag mono" id="${scene}-link" style="${at(130, 132, 'font-size:32px')}">${link}</div>` : ''}
     ${panel(
       film,
       `${scene}-window`,
       'claude',
       at(130, link ? 205 : 140, `width:${width}px;height:${link ? 705 : 760}px;font-size:34px`),
       said(film, `${scene}-said`, words, typing, 1.4) +
         printed(film, `${scene}-run`, `\n<u>●</u> <b>${whole(run)}</b>`, typing + 1.9) +
         question(film, `${scene}-asks`, asked, typing + 2.2, t(scene, 0, 0.92)),
     )}
     ${beside ?? ''}`,
    { from: 'left', blue: true },
  );
  if (link) film.pop(`#${scene}-link`, t(scene, 0, 0, 0.2));
}

export function overview(film) {
  const { say, texts } = film;
  const t = film.at;
  title(
    film,
    'what',
    say('From requirements to approved screens', 'Từ yêu cầu tới màn hình đã duyệt'),
    say('With dfw and your coding agent', 'Cùng dfw và trợ lý lập trình của bạn'),
    ['breads', 'baking'],
  );

  // The requirements: the real document of the example.
  const page = t('brief', 0, 0, -0.4);
  film.scene(
    'brief',
    `<div class="paper" id="paper" style="${at(130, 50, 'width:880px;height:830px;padding-top:50px')}"><h3>Morning Loaf: order bread for tomorrow</h3>
     <p>Morning Loaf is a small bakery. People come early, and the bread they want is often gone. They want to order the evening before and pick it up in the morning.</p>
     <h4>Who uses it</h4><ul><li><b>Guests</b> order from a phone, mostly in the evening, in under a minute.</li><li><b>The baker</b> reads the list at four in the morning, on a tablet beside the oven, with flour on the hands.</li></ul>
     <h4>Rules</h4><ul><li>Orders for tomorrow close at 20:00.</li><li>A pick-up time takes ten orders.</li><li>At most six of one bread in an order.</li><li>A bread that is sold out stays on the list and says so.</li></ul></div>
     <h1 id="page1" style="${at(1090, 300, 'width:720px')}">${say('One page of requirements.', 'Một trang yêu cầu.')}</h1>
     <h1 id="look-like" style="${at(1090, 300, 'width:720px')}">${say('What should it look like?', 'Giao diện sẽ trông thế nào?')}</h1>`,
    { from: 'up' },
  );
  film.move('#paper', page, 1.1, { translate: '0 1000px', rotate: '7deg' }, { translate: '0 0', rotate: '-2deg' });
  film.move('#paper', t('brief', 1), 6, { rotate: '-2deg' }, { rotate: '-3deg' }, EASE.line);
  film.rise('#page1', page + 0.8);
  film.move('#page1', t('brief', 1, 0.4), 0.25, { opacity: 1 }, { opacity: 0 });
  film.rise('#look-like', t('brief', 1, 0.5));

  // What must be there before the first line.
  const ready = [
    [say('dfw is installed', 'dfw đã cài xong'), 'dfw doctor'],
    [say('A git repository', 'Một git repository'), 'git init'],
    [say('The requirements in it', 'Có tài liệu yêu cầu'), 'docs/prd.md'],
  ];
  film.scene(
    'need',
    `${step('?', say('Before you begin', 'Trước khi bắt đầu'))}
     ${ready
       .map(
         ([what, how], i) =>
           `<div class="tick" id="ready${i}" style="${at(130, 170 + i * 125)}">${TICK}<span style="width:640px">${what}</span><span class="mono" style="font-size:40px">${how}</span></div>`,
       )
       .join('')}
     ${panel(
       film,
       'go-there',
       'terminal',
       at(130, 590, 'width:1660px;height:270px;font-size:42px'),
       command(film, 'go-folder', 'cd morning-loaf', t('need', 0, 0.75), 0.7) +
         command(film, 'go-claude', 'claude', t('need', 0, 1, -0.4), 0.4),
       '~',
     )}`,
    { blue: true, from: 'left' },
  );
  ready.forEach((_, i) => film.rise(`#ready${i}`, t('need', 0, 0.12 + i * 0.16), 30));

  // One line to the agent; then the questions that the document leaves open (from DESIGN.md of the example).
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
    `${step(1, say('Say what you want', 'Nói điều bạn muốn'))}
     ${panel(film, 'ask-window', 'claude', at(130, 140, 'width:1660px;height:285px;font-size:42px'), said(film, 'prompt-text', prompt(film), t('ask', 0, 0.15), 2.8))}
     ${rows.map(([q, a], i) => `<div class="row" id="row${i}" style="${at(130, 470 + i * 145, 'width:1660px')}"><strong>${q}</strong><span>${a}</span></div>`).join('')}`,
    { from: 'left' },
  );
  rows.forEach((_, i) => film.rise(`#row${i}`, t('ask', 1, 0.12 + i * 0.3)));

  // The three ideas in the Studio: try one, choose one.
  const look = t('ideas', 0, 0, -0.3);
  const tried = t('ideas', 1, 0);
  const chosen = t('ideas', 1, 0.5);
  film.scene(
    'ideas',
    `${step(2, say('Choose an idea', 'Chọn một ý tưởng'))}
     ${film.clip(
       'ideas-clip',
       'ideas',
       [
         [look, 'open', 0.3],
         [look + 1.2, 'open', 1.3],
         [look + 2.6, 'cards'],
         [tried - 0.4, 'recommended'],
         [tried, 'try'],
         [tried + 0.9, 'trying'],
         [chosen - 0.1, 'tried', 0.6],
         [chosen, 'choose', 0.1],
         [chosen + 0.5, 'writing'],
         [chosen + 1.6, 'sending'],
         [t('ideas', 1, 1, 1.3), 'heard', 1],
       ],
       [[look, 0.5, 0.5, 1]],
       at(240, 120, 'width:1440px;height:810px'),
     )}`,
    { blue: true, from: 'right' },
  );

  // Three looks, rendered by "dfw system options" and "dfw shoot --themes".
  film.scene(
    'directions',
    `${step(3, say('Choose a look', 'Chọn một diện mạo'))}
     ${[0, 1, 2].map((i) => phone(film, `d${i}`, `direction-${i}`, [220, 760, 1300][i], 120, 370)).join('')}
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

  const words = answers(film);
  const picked = phone(film, 'chosen', 'direction-0', 1420, 130, 360);
  decision(
    film,
    'pick',
    3,
    say('Say which one', 'Nói lựa chọn của bạn'),
    words.direction,
    texts.commands.direction,
    texts.asksDirection,
    picked,
  );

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
        [t('system', 0, 0.5), 'system', 4.2],
        [t('system', 0, 0.52), 'components'],
        [seen, 'components', 5.5],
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

  decision(
    film,
    'agree',
    4,
    say('Approve the design system', 'Duyệt hệ thống thiết kế'),
    words.system,
    texts.commands.system,
    texts.asksSystem,
    undefined,
    'http://127.0.0.1:4600/?page=system',
  );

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
    `<div class="term" id="check-term" style="${at(130, 110, 'width:1160px;height:390px')}"><div><u>●</u> <b>${film.typed('check-command', 'dfw check --states', t('check', 0, 0.02), 0.9)}</b></div><div id="check-out"><s>${escape(counts)}</s>\n${escape(tools.replaceAll(', ', '  '))}</div><div id="layout-line"><u>●</u> <b>${film.typed('layout-command', 'dfw layout check --states --no-system', t('check', 0, 0.42), 0.8)}</b></div><div id="layout-out"><s>${lines(texts.layout, 1)}</s></div></div>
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

  decision(
    film,
    'approve',
    5,
    say('Look, comment, approve', 'Xem, góp ý, duyệt'),
    words.screens,
    texts.commands.screens,
    texts.asksScreens,
    undefined,
    'http://127.0.0.1:4600',
  );

  // The approval locks the design.
  film.scene(
    'locked',
    `<div class="term" style="${at(130, 60, 'width:1660px;font-size:36px')}"><s>${lines(texts.approve, 1)}</s></div>
     ${PHONES.map((p, i) => phone(film, `a${i}`, p, 270 + i * 360, 210, 320)).join('')}${lock('big-lock', 830, 430, 260)}`,
    { from: 'up' },
  );
  PHONES.forEach((_, i) => {
    film.move(`#a${i}`, t('locked', 0, 0.55), 0.8, { translate: '0 0' }, { translate: `${(1.5 - i) * 120}px 0` }, EASE.both);
  });
  film.move('#big-lock', t('locked', 0, 0.5), 0.5, { translate: '0 -760px' }, { translate: '0 0' }, EASE.pop);
  shackle(film, 'big-lock', t('locked', 0, 1, 0.1));
  film.move('#big-lock', t('locked', 1, 0.5), 0.35, { rotate: '0deg' }, { rotate: '-7deg' }, EASE.pop);
  film.move('#big-lock', t('locked', 1, 0.5, 0.35), 0.35, { rotate: '-7deg' }, { rotate: '0deg' }, EASE.pop);

  // The handoff, with its real headings.
  const writes = t('handoff', 0, 0.05);
  film.scene(
    'handoff',
    `${step(6, say('Hand it over', 'Bàn giao'))}
     ${panel(
       film,
       'handoff-window',
       'claude',
       at(130, 140, 'width:940px;height:560px;font-size:34px'),
       said(film, 'handoff-said', words.handoff, writes, 0.9) +
         printed(film, 'handoff-out', `\n<u>●</u> <b>dfw handoff</b>\n<s>Wrote design/handoff/v1.md.</s>`, writes + 1.3),
     )}
     <div class="paper" id="handoff-page" style="${at(1140, 90, 'width:650px;height:820px;padding:44px 50px')}"><div class="mono" style="font-size:28px;margin-bottom:24px">design/handoff/v1.md</div>${texts.sections
       .map((s) => `<p style="margin-bottom:12px">${escape(s.replace(/^## /, ''))}</p>`)
       .join('')}</div>`,
    { blue: true, from: 'right' },
  );
  film.move('#handoff-page', writes + 1.5, 0.8, { translate: '0 1000px', rotate: '5deg' }, { translate: '0 0', rotate: '1deg' });

  // The commit, and the question where one is.
  const commits = t('commit', 0, 0.15);
  const status = t('commit', 1, 0.3);
  film.scene(
    'commit',
    `${step(7, say('Commit', 'Commit'))}
     ${panel(
       film,
       'commit-term',
       'terminal',
       at(70, 150, 'width:1780px;height:560px;font-size:36px'),
       command(film, 'add', 'git add docs design PRODUCT.md DESIGN.md .dfw', commits, 1.1) +
         command(film, 'commit-line', 'git commit -m "design: v1 approved"', commits + 1.3, 1) +
         printed(film, 'commit-gap', '\n', commits) +
         command(film, 'status-line', 'dfw status', status, 0.5) +
         printed(film, 'status-out', `<s>${lines(texts.status, 3)}</s>\n…`, status + 0.8),
     )}`,
    { from: 'up' },
  );

  const road = [
    say('Requirements', 'Yêu cầu'),
    say('Idea', 'Ý tưởng'),
    say('Look', 'Diện mạo'),
    say('Design system', 'Hệ thống thiết kế'),
    say('Screens', 'Màn hình'),
    say('Locked', 'Khoá'),
    say('Your code', 'Mã của bạn'),
  ];
  const stacks = ['React', 'Vue', 'Svelte', 'Angular', 'HTML'];
  film.scene(
    'build',
    `<div class="road" style="${at(160, 240)}">${road.map((r, i) => `${i ? `<i id="r${i}-line"></i>` : ''}<span id="r${i}" class="${i === road.length - 1 ? 'now' : ''}">${r}</span>`).join('')}</div>
     <div id="stacks" style="${at(160, 480, 'display:flex;gap:26px')}">${stacks.map((s, i) => `<h2 id="s${i}">${s}</h2>`).join('')}</div>`,
    { blue: true, from: 'left' },
  );
  road.forEach((_, i) => {
    film.move(`#r${i}`, t('build', 0, i * 0.1), 0.4, { opacity: 0, scale: 0.7 }, { opacity: 1, scale: 1 }, EASE.pop);
    if (i) film.move(`#r${i}-line`, t('build', 0, i * 0.1, -0.1), 0.2, { scale: '0 1' }, { scale: '1 1' });
  });
  stacks.forEach((_, i) => film.rise(`#s${i}`, t('build', 0, 0.45 + i * 0.1), 30));

  const yes = say('then: Yes', 'rồi: Yes');
  end(
    film,
    [
      ['terminal', 'cd morning-loaf && claude'],
      ['claude', prompt(film)],
      [
        '<span class="where studio">Studio</span>',
        say('Try it · Choose this one, then Send to AI', 'Try it · Choose this one, rồi Send to AI'),
      ],
      ['claude', `${words.direction}  (${yes})`],
      ['browser', 'http://127.0.0.1:4600'],
      ['claude', `${words.system}  (${yes})`],
      ['claude', `${words.screens}  (${yes})`],
      ['claude', words.handoff],
      ['terminal', 'git add docs design PRODUCT.md DESIGN.md .dfw\ngit commit -m "design: v1 approved"'],
    ],
    'guide/design.md',
    say('Design first. Then code.', 'Thiết kế trước. Viết mã sau.'),
    26,
  );
  return t('directions', 0, 1);
}
