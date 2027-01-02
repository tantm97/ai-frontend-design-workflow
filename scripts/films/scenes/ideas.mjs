// Three ideas first, then the looks of the one that was chosen.
import { escape, whole } from '../kit.mjs';
import { at, command, direction, end, key, menu, panel, phone, printed, question, said, step, TICK, title } from './parts.mjs';
import { prompt } from './start.mjs';

const LINK = 'http://127.0.0.1:4600/?page=explorations';

export function ideas(film) {
  const t = film.at;
  const { say, texts } = film;
  const clip = (name, times, camera) => film.clip(`${name}-clip`, 'ideas', times, camera);
  const place = (box) => film.place('ideas', box);

  title(
    film,
    'what',
    say('Ideas first, then themes', 'Ý tưởng trước, diện mạo sau'),
    say('The example: Morning Loaf, an invented bakery', 'Ví dụ: Morning Loaf, một tiệm bánh tưởng tượng'),
    ['idea-shelf', 'idea-usual', 'idea-counter'],
  );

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
           `<div class="tick" id="ready${i}" style="${at(130, 140 + i * 90, 'font-size:42px')}">${TICK}<span style="width:560px">${what}</span><span class="mono" style="font-size:34px">${how}</span></div>`,
       )
       .join('')}
     ${panel(film, 'go-there', 'terminal', at(130, 430, 'width:1660px;height:215px;font-size:36px'), command(film, 'go-folder', 'cd morning-loaf', t('need', 0, 0.3), 0.6) + command(film, 'go-claude', 'claude', t('need', 0, 0.5), 0.3), '~')}
     ${panel(film, 'ask-window', 'claude', at(130, 675, 'width:1660px;height:235px;font-size:36px'), said(film, 'prompt-text', prompt(film), t('need', 0, 0.68), 2))}`,
    { blue: true, from: 'left' },
  );
  ready.forEach((_, i) => film.rise(`#ready${i}`, t('need', 0, 0.05 + i * 0.1), 30));
  film.rise('#ask-window', t('need', 0, 0.6), 60);

  const far = [
    [say('Close to the usual', 'Gần với cái quen thuộc'), say('what these people know already', 'thứ mà khách đã biết')],
    [say('Balanced', 'Cân bằng'), say('suggested: a shop for everybody', 'được gợi ý: cửa hàng cho mọi người')],
    [say('Bold', 'Táo bạo'), say('to stand out', 'để nổi bật')],
  ];
  const takes = t('far', 0, 0.75);
  film.scene(
    'far',
    `${step(1, say('How far?', 'Táo bạo tới đâu?'))}
     ${panel(film, 'far-window', 'claude', at(130, 150, 'width:1660px;height:180px;font-size:40px'), `<u>●</u> ${say('How far may the ideas go?', 'Các ý tưởng được phép táo bạo tới đâu?')}`)}
     ${far.map(([name, why], i) => `<div class="row" id="far${i}" style="${at(130, 380 + i * 150, 'width:1660px;grid-template-columns:560px 1fr')}"><strong>${name}</strong><span>${why}</span></div>`).join('')}`,
    { from: 'right' },
  );
  far.forEach((_, i) => film.rise(`#far${i}`, t('far', 0, 0.2 + i * 0.12), 40));
  film.move('#far1', takes, 0.3, { boxShadow: '0 0 0 0 #15803d' }, { boxShadow: '0 0 0 9px #15803d' });

  // The link, and what it opens.
  const opens = t('open', 0, 0.42);
  film.scene(
    'open',
    `${step(2, say('Look at the three', 'Xem cả ba'))}
     <div class="tag mono" id="address" style="${at(1000, 40, 'font-size:32px')}">${LINK}</div>
     ${film.clip(
       'open-clip',
       'ideas',
       [
         [opens, 'open', 0.2],
         [t('open', 0, 1, 1), 'open', 1.5],
       ],
       [[opens, 0.5, 0.5, 1]],
       at(240, 120, 'width:1440px;height:810px'),
     )}`,
    { blue: true, from: 'up' },
  );
  film.pop('#address', t('open', 0, 0.1));
  film.rise('#open-clip', opens - 0.3, 900);

  const rec = place('rec');
  const first = t('cards', 0, 0);
  film.scene(
    'cards',
    clip(
      'cards',
      [
        [first - 0.4, 'cards', -0.4],
        [t('cards', 0, 1, 0.3), 'recommended', -0.6],
        [t('cards', 1, 0.2), 'recommended'],
        [t('cards', 1, 1, 0.8), 'recommended', 1.4],
      ],
      [
        [first - 0.4, 0.5, 0.5, 1],
        [t('cards', 0, 0.1), 0.19, 0.62, 0.56],
        [t('cards', 0, 0.55), 0.72, 0.62, 0.56],
        [t('cards', 1, 0), rec.x + 0.14, rec.y + 0.1, 0.45],
        [t('cards', 1, 0.6), 0.5, 0.5, 1],
      ],
    ),
    { from: 'left' },
  );

  const tries = t('try', 0, 0.2);
  film.scene(
    'try',
    clip(
      'try',
      [
        [tries - 0.8, 'try', -0.1],
        [tries + 0.65, 'try', 0.55],
        [tries + 0.7, 'trying', -0.1],
        [t('try', 0, 0.9), 'tried', -0.1],
        [t('try', 1, 0.3), 'tried', 1.5],
        [t('try', 1, 1, 0.5), 'back', 0.4],
      ],
      [
        [tries - 0.8, 0.5, 0.5, 1],
        [tries + 1.3, 0.5, 0.5, 0.86],
        [t('try', 1, 0.2), 0.5, 0.5, 1],
      ],
    ) + key('try-esc', 'Esc', 24, 420),
    { from: 'up' },
  );
  film.pop('#try-esc', t('try', 1, 0), -4);

  // The two switches. The list of a select is drawn by the system, so the film draws it.
  const [s, grey] = [t('switch', 0), t('switch', 1)];
  const width = 0.5;
  const [idea, theme] = [place('idea'), place('theme')];
  const left = Math.min(Math.max(idea.x - width / 2, 0), 1 - width);
  const onStage = (x) => 160 + ((x - left) / width) * 1600;
  film.scene(
    'switch',
    clip(
      'switch',
      [
        [s - 0.4, 'switch'],
        [t('switch', 0, 0.68), 'switch', 1.3],
        [t('switch', 0, 0.78), 'one', -1],
        [grey, 'grey', -0.1],
        [t('switch', 1, 1, 0.8), 'grey', 2],
      ],
      [
        [s - 0.4, 0.5, 0.5, 1],
        [s + 0.2, idea.x, 0.25, width],
        [t('switch', 0, 0.76), 0.5, 0.5, 1],
        [grey, theme.x, 0.25, width],
      ],
    ) +
      menu('idea-menu', texts.ideaMenu, onStage(idea.x - idea.width * 0.2), 40 + (idea.y + idea.height / 2) * 1800, 'The counter') +
      `<div class="tag" id="later" style="${at(560, 190, 'font-size:34px')}">${escape(texts.themesLater)}</div>`,
    { from: 'right' },
  );
  film.move('#idea-menu', s + 1.3, 0.25, { scale: '1 0', opacity: 0 }, { scale: '1 1', opacity: 1 });
  film.move('#idea-menu', t('switch', 0, 0.68), 0.15, { opacity: 1 }, { opacity: 0 });
  film.pop('#later', t('switch', 1, 0.45));

  const c = t('choose', 0);
  const card = place('choose');
  film.scene(
    'choose',
    clip(
      'choose',
      [
        [c - 0.4, 'choose', -0.3],
        [t('choose', 0, 0.35), 'choose', 0.4],
        [t('choose', 0, 0.5), 'writing'],
        [t('choose', 0, 1), 'sending'],
        [t('choose', 0, 1, 1.2), 'sent', 0.3],
        [t('choose', 1, 0.5), 'heard', -0.1],
        [t('choose', 1, 1, 0.9), 'heard', 1.6],
      ],
      [
        [c - 0.4, 0.5, 0.5, 1],
        [t('choose', 0, 0.12), card.x + 0.08, 0.7, 0.55],
      ],
    ) + panel(film, 'heard', 'claude', at(960, 660, 'width:900px;height:250px;font-size:32px'), `<u>●</u> ${escape(texts.choice)}`),
    { from: 'up' },
  );
  film.rise('#heard', t('choose', 1, 0.1), 80);

  const o = t('other', 0);
  film.scene(
    'other',
    clip(
      'other',
      [
        [o - 0.4, 'other'],
        [t('other', 0, 1, 1.1), 'asking', 0],
      ],
      [
        [o - 0.4, 0.5, 0.5, 1],
        [o + 1, 0.35, place('other').y, 0.7],
      ],
    ),
    { from: 'left' },
  );

  const lists = t('recorded', 1, 0.35);
  const status = texts.ideaList.split('\n').filter((l) => !l.startsWith(' '));
  film.scene(
    'recorded',
    `${step(3, say('What is written down', 'Điều được ghi lại'))}
     ${panel(film, 'record', 'claude', at(70, 130, 'width:1780px;height:410px;font-size:29px'), `<u>●</u> <b>${whole(texts.commands.choose)}</b>\n<s>${escape(texts.chosen)}</s>`)}
     ${panel(film, 'list', 'terminal', at(70, 580, 'width:1780px;height:320px;font-size:31px'), command(film, 'list-line', 'dfw idea list', lists, 0.7) + printed(film, 'list-out', escape(status.join('\n')).replace(/\[chosen[^\]]*\]/, '<s>$&</s>'), lists + 1))}`,
    { blue: true, from: 'up' },
  );
  film.rise('#list', t('recorded', 1, 0), 80);

  // The looks of the chosen idea.
  const th = t('themes', 0);
  const wakes = film.place('looks', 'theme');
  const looks = [0, 1.1, 2.2, 3.4].map((later) => t('themes', 1, 0.1) + later);
  film.scene(
    'themes',
    film.clip(
      'themes-clip',
      'looks',
      [
        [th - 0.4, 'looks'],
        [t('themes', 0, 1), 'looks', 1.6],
        [looks[0], 'warm-craft', -0.2],
        [looks[1], 'nature-organic', -0.1],
        [looks[2], 'playful-bold', -0.1],
        [looks[3], 'picked', -0.1],
        [looks[3] + 1.4, 'picked', 1],
      ],
      [
        [th - 0.4, 0.5, 0.5, 1],
        [t('themes', 1, 0, -0.2), 0.478, 0.4, 0.42],
      ],
    ) +
      `<div class="ring" id="awake" style="${at(160 + (wakes.x - wakes.width / 2) * 1600 - 14, 30 + (wakes.y - wakes.height / 2) * 1600 * (810 / 1440) - 6, `width:${wakes.width * 1600 + 28}px;height:64px`)}"></div>
      <div class="stamp" id="this-look" style="${at(1230, 760)}">${say('This look', 'Diện mạo này')}</div>`,
    { from: 'right' },
  );
  film.pop('#awake', t('themes', 0, 0.75));
  film.move('#awake', t('themes', 1, 0, -0.3), 0.2, { opacity: 1 }, { opacity: 0 });
  film.pop('#this-look', looks[3] + 0.5, -4);

  const says = t('yes', 0, 0.3);
  film.scene(
    'yes',
    `${step(4, say('The last word', 'Nói lời cuối'))}
     ${panel(
       film,
       'yes-window',
       'claude',
       at(130, 140, 'width:1240px;height:770px;font-size:33px'),
       said(film, 'yes-said', direction(film), says, 1.4) +
         printed(film, 'yes-run', `\n<u>●</u> <b>${whole(texts.commands.direction)}</b>`, t('yes', 1, 0)) +
         question(film, 'yes-asks', texts.asksDirection, t('yes', 1, 0.15), t('yes', 1, 1, 0.2)),
     )}
     ${phone(film, 'yes-phone', 'direction-0', 1430, 130, 360)}`,
    { blue: true, from: 'left' },
  );

  const a = t('aside', 0);
  film.scene(
    'aside',
    film.clip(
      'aside-clip',
      'looks',
      [
        [a - 0.4, 'aside'],
        [t('aside', 0, 0.4), 'unfolded', -0.2],
        [t('aside', 0, 1, 1.1), 'unfolded', 2],
      ],
      [[a - 0.4, 0.5, 0.5, 1]],
    ) + `<div class="tag mono" id="bring" style="${at(620, 850, 'font-size:34px')}">dfw idea open usual</div>`,
    { from: 'up' },
  );
  film.pop('#bring', t('aside', 0, 0.75));

  const studio = '<span class="where studio">Studio</span>';
  end(
    film,
    [
      ['terminal', 'cd morning-loaf && claude'],
      ['claude', prompt(film)],
      ['browser', LINK],
      [studio, say('Try it  use the idea, Esc  back', 'Try it  dùng thử, Esc  trở lại')],
      [
        studio,
        say('Choose this one, then Send to AI · Ask for something else', 'Choose this one, rồi Send to AI · Ask for something else'),
      ],
      [studio, say('Idea: Side by side · one idea · All on the canvas', 'Idea: Side by side · một ý tưởng · All on the canvas')],
      ['terminal', 'dfw idea list'],
      ['claude', `${direction(film)}  (${say('then: Yes', 'rồi: Yes')})`],
    ],
    'guide/design.md',
    say('First how it works. Then how it looks.', 'Chạy thế nào trước. Đẹp thế nào sau.'),
  );
  return t('open', 0, 1, 0.6);
}
