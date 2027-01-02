// After the approval: a refused edit, one screen that changes, and the running app beside the design.
import { EASE, escape, whole } from '../kit.mjs';
import { at, command, end, lock, panel, phone, PHONES, printed, question, said, shackle, step, tablet, TICK, title } from './parts.mjs';

export function after(film) {
  const t = film.at;
  const { say, texts } = film;
  const add = 'git add docs design PRODUCT.md DESIGN.md .dfw';
  const commit = 'git commit -m "design: three later pick-up times, v2"';
  const verify = 'dfw verify --screens breads --url http://localhost:3000';
  const words = {
    wish: say(
      'Guests want to come later: add 9:30, 10:00 and 10:30 to the pick-up times.',
      'Khách muốn lấy muộn hơn: thêm giờ 9:30, 10:00 và 10:30.',
    ),
    again: say('Good. I approve it. Then write the handoff.', 'Ổn rồi. Mình duyệt. Rồi viết bản bàn giao.'),
    build: say(
      'Build the app from design/handoff/v2.md, and start it on port 3000.',
      'Viết ứng dụng theo design/handoff/v2.md, rồi chạy ở cổng 3000.',
    ),
    mend: say(
      'The sold-out bread is missing in the list. Add it, as in the design.',
      'Danh sách thiếu loại bánh đã bán hết. Thêm vào, đúng như thiết kế.',
    ),
  };

  title(
    film,
    'what',
    say('After the approval', 'Sau khi duyệt'),
    say('Guarded · changed on purpose · compared with the app', 'Được giữ · sửa có chủ ý · so với ứng dụng'),
    ['breads', 'pickup'],
  );

  // What the hook answers to an edit of the approved screen.
  film.scene(
    'locked',
    `<div class="term" style="${at(130, 240, 'width:1110px;height:450px;font-size:34px')}"><div id="try"><u>●</u> <b>Edit</b>(design/screens/pickup/a.html)</div>\n<div id="refused"><em>${escape(texts.refused)}</em></div></div>
     ${phone(film, 'locked-phone', 'pickup', 1340, 70, 410)}${lock('l', 1470, 330, 160)}`,
    { blue: true },
  );
  film.move('#locked-phone', t('locked', 0, 0, -0.3), 0.9, { translate: '0 900px' }, { translate: '0 0' });
  film.pop('#l', t('locked', 0, 0.1));
  shackle(film, 'l', t('locked', 0, 0.35));
  film.rise('#try', t('locked', 0, 0.6), 20);
  film.move('#refused', t('locked', 1, 0.05), 0.15, { opacity: 0 }, { opacity: 1 });
  film.move('#l', t('locked', 1, 0.05), 0.3, { rotate: '0deg' }, { rotate: '-9deg' }, EASE.pop);
  film.move('#l', t('locked', 1, 0.05, 0.3), 0.3, { rotate: '-9deg' }, { rotate: '0deg' }, EASE.pop);

  // What the user says, and what is asked.
  const wishes = t('wish', 0, 0.75);
  film.scene(
    'wish',
    `${step(1, say('Say what changes', 'Nói điều cần đổi'))}
     ${panel(
       film,
       'wish-window',
       'claude',
       at(130, 140, 'width:1240px;height:770px;font-size:30px'),
       said(film, 'wish-said', words.wish, wishes, 1.8) +
         printed(film, 'wish-run', `\n<u>●</u> <b>${whole(texts.commands.reopen)}</b>`, wishes + 2.3) +
         question(film, 'wish-asks', texts.asksReopen, wishes + 2.6, t('wish', 1, 1, 1)),
     )}
     ${phone(film, 'wish-phone', 'pickup', 1430, 130, 360)}`,
    { from: 'left' },
  );

  // One of four screens opens.
  const open = t('reopen', 0, 0.2);
  film.scene(
    'reopen',
    `<div class="term" style="${at(130, 60, 'width:1660px;font-size:38px')}"><s>${escape(texts.reopen.split('\n')[1])}</s></div>
     ${PHONES.map((p, i) => phone(film, `o${i}`, p, 200 + i * 400, 240, 320) + lock(`ol${i}`, 320 + i * 400, 480, 100)).join('')}`,
    { from: 'up' },
  );
  shackle(film, 'ol1', open, true);
  film.move('#ol1', open + 0.5, 0.4, { opacity: 1 }, { opacity: 0 });
  film.move('#o1', open + 0.2, 0.6, { translate: '0 0', scale: 1 }, { translate: '0 -8px', scale: 1.06 }, EASE.both);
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

  // The second approval, in the chat, and its commit.
  const agrees = t('commit', 0, 0);
  film.scene(
    'commit',
    `${step(2, say('Approve again, and commit', 'Duyệt lại, và commit'))}
     ${panel(
       film,
       'commit-window',
       'claude',
       at(70, 140, 'width:1780px;height:360px;font-size:34px'),
       said(film, 'commit-said', words.again, agrees, 0.9) +
         printed(
           film,
           'commit-out',
           `<u>●</u> <b>${whole(texts.commands.again)}</b>\n<s>  ${escape(texts.approve2.split('\n')[0])}</s>\n<u>●</u> <b>dfw handoff</b>\n<s>  ${escape(texts.handoff2.split('. ')[0])}.</s>`,
           agrees + 1.1,
         ),
     )}
     ${panel(
       film,
       'commit-term',
       'terminal',
       at(70, 560, 'width:1780px;height:260px;font-size:38px'),
       command(film, 'commit-add', add, agrees + 1.7, 0.7) + command(film, 'commit-line', commit, agrees + 2.4, 0.8),
     )}`,
    { blue: true, from: 'left' },
  );

  // The app that somebody built.
  film.scene(
    'app',
    `${step(3, say('Run the app', 'Chạy ứng dụng'))}
     <div class="window" id="app" style="${at(130, 135, 'width:600px;height:785px')}"><div style="height:58px;background:#cfd6ee;color:#101a3c;font:600 26px/58px 'JetBrains Mono',monospace;padding-left:28px">localhost:3000</div><img alt="" style="width:100%;display:block" src="${film.image('verify-app.png')}"></div>
     ${panel(
       film,
       'app-window',
       'claude',
       at(790, 190, 'width:1010px;height:300px;font-size:36px'),
       said(film, 'app-said', words.build, t('app', 0, 0.5), 1.6),
     )}
     <div class="note" id="app-note" style="${at(800, 550, 'width:1000px')}">${say('Or start it as always, for example with <span class="mono" style="white-space:nowrap">npm run dev</span>', 'Hoặc chạy như mọi khi, ví dụ bằng <span class="mono" style="white-space:nowrap">npm run dev</span>')}</div>`,
    { from: 'right' },
  );
  film.move('#app', t('app', 0, 0, -0.3), 0.9, { translate: '0 950px' }, { translate: '0 0' });
  film.rise('#app-window', t('app', 0, 0.35), 40);
  film.rise('#app-note', t('app', 1, 0.1), 20);

  // The commands that compare it.
  const begins = t('verify', 0, 0.35);
  const shot = t('verify', 0, 1);
  const pictures = texts.verify.split('\n').slice(0, 9);
  film.scene(
    'verify',
    `${step(4, say('Compare', 'So sánh'))}
     ${panel(
       film,
       'verify-term',
       'terminal',
       at(130, 140, 'width:1660px;height:770px;font-size:33px'),
       command(film, 'verify-studio', 'dfw studio start', begins, 0.6) +
         printed(film, 'verify-running', `<s>${escape(texts.studio.split('\n')[0])}</s>\n `, begins + 0.8) +
         command(film, 'verify-command', verify, t('verify', 0, 0.7), 1.2) +
         printed(film, 'verify-out', pictures.map((l) => (l.includes('%') ? `<s>${escape(l)}</s>` : escape(l))).join('\n'), shot + 0.4),
     )}
     <div class="tag" id="verify-more" style="${at(560, 46, 'font-size:28px')}">${say('Behind a sign-in: add --session &lt;file&gt; · other states: --steps &lt;file&gt; · guide/versions.md', 'Trang sau đăng nhập: thêm --session &lt;file&gt; · trạng thái khác: --steps &lt;file&gt; · guide/versions.md')}</div>
     <div id="flash" style="inset:0;background:#fff"></div>`,
    { blue: true, from: 'up' },
  );
  film.pop('#verify-more', shot + 1.2);
  film.move('#flash', shot, 0.12, { opacity: 0 }, { opacity: 0.9 }, EASE.line);
  film.move('#flash', shot + 0.12, 0.4, { opacity: 0.9 }, { opacity: 0 }, EASE.line);

  // The three pictures of "dfw verify", then the place that differs.
  const names = [say('Design', 'Thiết kế'), say('App', 'Ứng dụng'), say('What differs', 'Chỗ khác nhau')];
  const missing = t('compare', 1, 0);
  film.scene(
    'compare',
    `<div id="three" style="inset:0;transform-origin:0 0">${['design', 'app', 'diff'].map((k, i) => tablet(film, `v${i}`, `verify-${k}`, 60 + i * 620, 130)).join('')}
     ${names.map((n, i) => `<div class="tag" id="n${i}" style="${at(60 + i * 620, 50)}">${n}</div>`).join('')}
     <div class="ring" id="red" style="${at(1318, 526, 'width:262px;height:128px')}"></div><div class="ring" id="gap" style="${at(698, 526, 'width:262px;height:128px;border-style:dashed')}"></div></div><div class="tag mono" id="where-pictures" style="${at(500, 888, 'font-size:29px')}">.dfw/shots/verify/breads/tablet-*.png</div>`,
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
      'claude',
      words.mend,
    ],
    [
      say('Change the design', 'Đổi thiết kế'),
      say('The app is right. Open this screen, and let the design follow.', 'Ứng dụng đúng. Mở lại màn hình này, cho thiết kế đi theo.'),
      'terminal',
      texts.commands.follow,
    ],
  ];
  film.scene(
    'decide',
    `${step(5, say('Decide', 'Quyết định'))}
     ${ways
       .map(
         ([heading, text, kind, typed], i) =>
           `<div class="choice" id="way${i}" style="${at(70 + i * 905, 170, 'width:875px;height:300px')}"><h2>${heading}</h2><p style="font-size:35px">${text}</p></div>
            ${panel(film, `way${i}-type`, kind, at(70 + i * 905, 510, 'width:875px;height:380px;font-size:34px'), `<u>${kind === 'claude' ? '&gt;' : '$'}</u> <b>${whole(typed)}</b>`)}`,
       )
       .join('')}`,
    { blue: true, from: 'left' },
  );
  for (const [i, share] of /** @type {const} */ ([
    [0, 0.52],
    [1, 0.76],
  ])) {
    const [side, far] = [i ? 1000 : -1000, t('decide', 0, share)];
    film.move(`#way${i}`, far, 0.6, { translate: `${side}px 0` }, { translate: '0 0' });
    film.move(`#way${i}-type`, far + 0.3, 0.6, { translate: `${side}px 0` }, { translate: '0 0' });
  }

  // The app is mended: the same command again.
  const second = t('again', 0, 0.4);
  const same = texts.verified
    .split('\n')
    .filter((l) => !l.includes('.png'))
    .slice(0, 3);
  film.scene(
    'again',
    `${step(6, say('Compare again', 'So lại'))}
     ${panel(
       film,
       'again-term',
       'terminal',
       at(70, 140, 'width:1080px;height:400px;font-size:30px'),
       command(film, 'again-line', verify, second, 0.8) + printed(film, 'again-out', `<s>${escape(same.join('\n'))}</s>`, second + 1.2),
     )}
     <div class="tick" id="same" style="${at(130, 640, 'font-size:54px')}">${TICK}<span>${say('Nothing differs', 'Không còn gì khác')}</span></div>
     ${tablet(film, 'mended', 'verified-app', 1220, 120, 580)}
     <div class="ring" id="there" style="${at(1229, 500, 'width:285px;height:130px')}"></div>`,
    { from: 'up' },
  );
  film.move('#mended', t('again', 0, 0, -0.2), 0.8, { translate: '0 950px' }, { translate: '0 0' });
  film.pop('#there', t('again', 0, 0.55));
  film.rise('#same', second + 1.4, 30);

  const yes = say('then: Yes', 'rồi: Yes');
  end(
    film,
    [
      ['claude', `${words.wish}  (${yes})`],
      ['claude', `${words.again}  (${yes})`],
      ['terminal', `${add}\n${commit}`],
      ['claude', words.build],
      ['terminal', 'dfw studio start'],
      ['terminal', verify],
      ['claude', words.mend],
      ['terminal', `# ${say('or, when the app is right:', 'hoặc, khi ứng dụng đúng:')}\n${texts.commands.follow}`],
    ],
    'guide/versions.md',
    say('Approved stays approved.', 'Đã duyệt là giữ nguyên.'),
  );
  return t('compare', 0, 1, 0.3);
}
