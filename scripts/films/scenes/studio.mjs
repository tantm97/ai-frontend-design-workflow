// The Studio: open it, look, edit, comment, see the answer, approve, and stop it.
import { escape, whole } from '../kit.mjs';
import { at, command, end, key, panel, phone, printed, question, said, step } from './parts.mjs';

export function studio(film) {
  const t = film.at;
  const { say, texts } = film;
  const clip = (name, times, camera) => film.clip(`${name}-clip`, 'review', times, camera);

  const keys = (id, names, top = 420) =>
    `<div class="keys" id="${id}" style="${at(24, top)}">${names.map((n) => `<div class="key">${n}</div>`).join('')}</div>`;

  // Every screen on one canvas; what the film is for.
  const first = t('canvas', 0, 0, -0.5);
  film.scene(
    'canvas',
    clip(
      'canvas',
      [
        [0, 'canvas'],
        [t('canvas', 1, 1, 0.6), 'move', -0.1],
      ],
      [
        [0, 0.5, 0.5, 1],
        [first + 1, 0.42, 0.42, 0.7],
        [t('canvas', 1, 0.4), 0.5, 0.5, 1],
      ],
    ),
  );

  // Where it comes from: the link of the agent, or a command.
  const starts = t('open', 1, 0.1);
  film.scene(
    'open',
    `${step(1, say('Open it', 'Mở Studio'))}
     ${panel(
       film,
       'open-link',
       'claude',
       at(130, 140, 'width:1660px;height:210px;font-size:36px'),
       `<u>●</u> ${say('The screens are ready. Look at them in the Studio:', 'Các màn hình đã xong. Mời bạn xem trong Studio:')}\n  <b>http://127.0.0.1:4600</b>`,
     )}
     ${panel(
       film,
       'open-term',
       'terminal',
       at(130, 400, 'width:1660px;height:300px;font-size:38px'),
       command(film, 'open-line', 'dfw studio start', starts, 0.7) +
         printed(film, 'open-out', `<s>${escape(texts.studio)}</s>`, starts + 1),
     )}
     <div class="note" id="open-need" style="${at(134, 868, 'font-size:34px;width:1650px')}">${say('Needed: dfw is installed, and the project has a design.', 'Cần có: dfw đã cài xong, và dự án đã có thiết kế.')}</div>
     <div id="open-browser" class="row" style="${at(130, 740, 'width:1660px;grid-template-columns:auto 1fr')}"><span class="where browser">${say('Browser', 'Trình duyệt')}</span><span class="mono">http://127.0.0.1:4600</span></div>`,
    { blue: true, from: 'left' },
  );
  film.rise('#open-need', t('open', 0, 0.05), 20);
  film.rise('#open-link', t('open', 0, 0.45), 60);
  film.rise('#open-term', t('open', 1, 0), 60);
  film.rise('#open-browser', t('open', 1, 0.7), 40);

  // Move, zoom, and back to everything.
  const mv = t('move', 0);
  film.scene(
    'move',
    clip(
      'move',
      [
        [mv - 0.4, 'move'],
        [t('move', 0, 0.22), 'zoom', -0.1],
        [t('move', 0, 0.62), 'fit', -0.7],
        [t('move', 0, 0.8), 'fit', -0.1],
        [t('move', 0, 1, 1), 'play', -0.1],
      ],
      [[mv - 0.4, 0.5, 0.5, 1]],
    ) +
      keys('zoom-keys', [say('⌘ / Ctrl', '⌘ / Ctrl'), say('scroll', 'cuộn')], 850) +
      keys('fit-keys', ['Shift', '1'], 850),
    { from: 'up' },
  );
  film.pop('#zoom-keys', t('move', 0, 0.25));
  film.move('#zoom-keys', t('move', 0, 0.66), 0.2, { opacity: 1 }, { opacity: 0 });
  film.pop('#fit-keys', t('move', 0, 0.72));

  // The page of the design system: its contents, a name, a card.
  const b = t('system', 0, 0, -0.4);
  const finds = t('system', 0, 0.62);
  const card = t('system', 1, 0, -0.2);
  const folded = t('system', 1, 0.62);
  const contents = film.place('book', 'contents');
  film.scene(
    'system',
    film.clip(
      'system-clip',
      'book',
      [
        [b, 'before', 0.2],
        [b + 0.9, 'book', -1.2],
        [b + 1.6, 'book'],
        [finds, 'find'],
        [t('system', 0, 1, 0.3), 'found'],
        [card + 0.5, 'card'],
        [folded - 0.5, 'rules'],
        [folded, 'folded'],
        [t('system', 1, 1, 0.9), 'unfolded', 1],
      ],
      [
        [b, 0.5, 0.5, 1],
        [finds - 0.6, contents.x + 0.12, 0.3, 0.55],
        [card, film.place('book', 'card').x, 0.46, 0.66],
      ],
    ),
    { from: 'left' },
  );

  const p = t('play', 0, 0.1);
  film.scene(
    'play',
    clip(
      'play',
      [
        [p - 0.5, 'play', 0.2],
        [p + 0.3, 'playing'],
        [t('play', 0, 1, 1.5), 'played'],
        [t('play', 1, 0.6), 'played', 0.2],
        [t('play', 1, 1, 0.5), 'back', -0.1],
      ],
      [
        [p, 0.5, 0.5, 1],
        [p + 0.6, 0.5, 0.52, 0.86],
      ],
    ) +
      key('p-key', 'P', 24, 420) +
      key('esc-key', 'Esc', 24, 580),
    { from: 'left' },
  );
  film.pop('#p-key', p, -4);
  film.pop('#esc-key', t('play', 1, 0), -4);

  const i0 = t('inspect', 0);
  const price = film.place('review', 'price');
  const goes = [0.4, 0.58, 0.74].map((share) => t('inspect', 2, share));
  film.scene(
    'inspect',
    clip(
      'inspect',
      [
        [i0 - 0.4, 'inspect'],
        [i0 + 0.9, 'inspected'],
        [t('inspect', 0, 1), 'inspected', 2],
        [t('inspect', 1, 0.1), 'hover', -0.7],
        [t('inspect', 1, 0.45), 'hover'],
        [t('inspect', 1, 1, 0.5), 'price', 1.2],
        [goes[0], 'Escape', -0.1],
        [goes[1], 'Enter', -0.1],
        [goes[2], 'Tab', -0.1],
        [goes[2] + 1.6, 'Tab', 1],
      ],
      [
        [i0, 0.5, 0.5, 1],
        [t('inspect', 0, 0.3), 0.8, 0.72, 0.5],
        [t('inspect', 0, 0.68), 0.82, 0.8, 0.4],
        [t('inspect', 1, 0), price.x + 0.06, price.y, 0.42],
        [t('inspect', 1, 1, 0.2), 0.73, 0.32, 0.56],
      ],
    ) + ['Esc', 'Enter', 'Tab'].map((k, i) => key(`go${i}`, k, 24, 340 + i * 150)).join(''),
    { from: 'up' },
  );

  goes.forEach((when, i) => film.pop(`#go${i}`, when, -4));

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
    ) +
      key('e-key', '2×', 24, 420) +
      keys('undo-keys', ['⌘ / Ctrl', 'Z'], 850),
    { from: 'right' },
  );
  film.pop('#e-key', e, -4);
  film.pop('#undo-keys', t('edit', 1, 0.55));

  const c = t('comment', 0);
  const send = t('comment', 2);
  film.scene(
    'comment',
    clip(
      'comment',
      [
        [c, 'comment', 0.05],
        [t('comment', 0, 0.7), 'writing'],
        [t('comment', 1, 0), 'more', -0.5],
        [send - 0.9, 'send', -0.5],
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

  // Nobody listens: the line that the button copies, and where it goes.
  const l = t('listen', 0);
  const paste = t('listen', 0, 0.75);
  film.scene(
    'listen',
    `${film.clip(
      'listen-clip',
      'idle',
      [
        [l - 0.4, 'idle'],
        [t('listen', 0, 0.45), 'copied', -0.6],
        [t('listen', 0, 0.75), 'end', -0.2],
      ],
      [
        [l - 0.4, 0.5, 0.5, 1],
        [l + 0.5, 0.82, 0.25, 0.42],
      ],
      at(400, 40, 'width:1120px;height:630px'),
    )}
     ${panel(film, 'listen-window', 'claude', at(130, 710, 'width:1660px;height:200px;font-size:42px'), said(film, 'listen-said', texts.request, paste, 0.8))}`,
    { blue: true, from: 'right' },
  );
  film.rise('#listen-window', t('listen', 0, 0.6), 80);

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
        [t('verify', 0, 1, 0.8), 'reply', -0.5],
        [t('verify', 1, 1), 'reply', 1.8],
        [t('verify', 2, 0), 'settle', -0.1],
        [t('verify', 2, 1, 1), 'end', -0.3],
      ],
      [
        [v - 0.4, 0.5, 0.5, 1],
        [v + 0.6, 0.8, 0.6, 0.44],
        [t('verify', 0, 1, 0.5), 0.8, 0.38, 0.44],
      ],
    ),
    { from: 'up' },
  );

  // The approval is given in the chat, not in the Studio.
  const says = t('approve', 0, 0.3);
  const words = say('The four screens are good. I approve them.', 'Bốn màn hình đều ổn. Mình duyệt.');
  film.scene(
    'approve',
    `${step(2, say('Approve', 'Duyệt'))}
     ${panel(
       film,
       'approve-window',
       'claude',
       at(130, 140, 'width:1240px;height:770px;font-size:34px'),
       said(film, 'approve-said', words, says, 1.1) +
         printed(film, 'approve-run', `\n<u>●</u> <b>${whole(texts.commands.screens)}</b>`, says + 1.5) +
         question(film, 'approve-asks', texts.asksScreens, says + 1.8, t('approve', 0, 1, 0.9)),
     )}
     ${phone(film, 'approve-phone', 'breads', 1430, 130, 360)}`,
    { blue: true, from: 'left' },
  );

  const stops = t('stop', 0, 0.3);
  film.scene(
    'stop',
    `${step(3, say('Stop it', 'Tắt Studio'))}
     ${panel(
       film,
       'stop-term',
       'terminal',
       at(130, 280, 'width:1660px;height:270px;font-size:44px'),
       command(film, 'stop-line', 'dfw studio stop', stops, 0.8) + printed(film, 'stop-out', `<s>${escape(texts.stop)}</s>`, stops + 1.1),
     )}
     <div class="note" id="stop-note" style="${at(134, 620, 'width:1650px')}">${say('Screens and comments stay in the folder of the project.', 'Màn hình và nhận xét vẫn nằm trong thư mục dự án.')}</div>`,
    { from: 'up' },
  );
  film.rise('#stop-note', stops + 1.3, 20);

  const studioTag = '<span class="where studio">Studio</span>';
  end(
    film,
    [
      ['terminal', 'dfw studio start'],
      ['browser', 'http://127.0.0.1:4600'],
      [studioTag, say('Shift 1  everything · P  try it, Esc  back', 'Shift 1  xem tất cả · P  bấm thử, Esc  trở lại')],
      [
        studioTag,
        say(
          'Click  just what you see · Esc  up, Enter  in, Tab  beside',
          'Bấm  chọn đúng cái bạn thấy · Esc  lên, Enter  vào, Tab  bên cạnh',
        ),
      ],
      [studioTag, say('Double-click  edit a text · ⌘/Ctrl Z  undo', 'Bấm đúp  sửa chữ · ⌘/Ctrl Z  hoàn tác')],
      [
        studioTag,
        say('Page Design System: Contents, Find by name, For developers', 'Trang Design System: Contents, Find by name, For developers'),
      ],
      [
        studioTag,
        say('C  comment, then Send to AI · To verify: resolve, or Reply', 'C  nhận xét, rồi Send to AI · To verify: resolve, hoặc Reply'),
      ],
      ['claude', texts.request],
      ['claude', `${words}  (${say('then: Yes', 'rồi: Yes')})`],
      ['terminal', 'dfw studio stop'],
    ],
    'guide/studio.md',
    say('Look. Click. Say it.', 'Nhìn. Bấm. Nói ra.'),
    26,
  );
  return t('inspect', 0, 0.62);
}
