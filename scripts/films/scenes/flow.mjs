// The Flow page: the way through the screens, a button that leads nowhere, and a walk.
import { escape } from '../kit.mjs';
import { at, command, end, key, panel, phone, PHONES, printed, step } from './parts.mjs';

export function flow(film) {
  const t = film.at;
  const { say, texts } = film;
  const clip = (name, times, camera) => film.clip(`${name}-clip`, 'walk', times, camera);
  const place = (box) => film.place('walk', box);

  const lefts = [110, 560, 1010, 1460];
  film.scene(
    'what',
    `<h1 id="what-title" style="${at(110, 40, 'width:1700px;font-size:84px')}">${say('Walk through your design', 'Đi thử trong bản thiết kế')}</h1>
     ${PHONES.map((p, i) => phone(film, `w${i}`, p, lefts[i], 185 + (i % 2) * 40, 330)).join('')}
     <svg id="way" viewBox="0 0 1920 1080" style="left:0;top:0;width:1920px;height:1080px"><path d="M285 560C420 420 600 420 735 600S1050 760 1185 560" fill="none" stroke="#ffd166" stroke-width="12" stroke-linecap="round" stroke-dasharray="4 30"/></svg>`,
    { blue: true },
  );
  PHONES.forEach((_, i) =>
    film.move(
      `#w${i}`,
      0.1 + i * 0.15,
      0.9,
      { translate: '0 1000px', rotate: '6deg' },
      { translate: '0 0', rotate: `${i % 2 ? 2 : -2}deg` },
    ),
  );
  film.move('#way', t('what', 0, 0.45), 2.2, { clipPath: 'inset(0 100% 0 0)' }, { clipPath: 'inset(0 0 0 0)' });

  const starts = t('need', 0, 0.45);
  film.scene(
    'need',
    `${step(1, say('Open the page Flow', 'Mở trang Flow'))}
     <div class="note" id="need-note" style="${at(134, 130, 'font-size:36px;width:1650px')}">${say('Needed: dfw is installed, and the project has screens.', 'Cần có: dfw đã cài xong, dự án đã có màn hình.')}</div>
     ${panel(film, 'need-term', 'terminal', at(130, 210, 'width:760px;height:400px;font-size:30px'), command(film, 'need-line', 'dfw studio start', starts, 0.7) + printed(film, 'need-out', `<s>${escape(texts.studio)}</s>`, starts + 0.9))}
     ${film.clip(
       'need-clip',
       'walk',
       [
         [t('need', 0, 0.8), 'before', 0.2],
         [t('need', 0, 1, 0.6), 'map', -1],
         [t('need', 0, 1, 1.8), 'map'],
       ],
       [[t('need', 0, 0.5), 0.35, 0.4, 0.7]],
       at(930, 210, 'width:900px;height:506px'),
     )}
     <div class="row" id="need-address" style="${at(130, 770, 'width:1700px;grid-template-columns:auto 1fr')}"><span class="where browser">${say('Browser', 'Trình duyệt')}</span><span class="mono">http://127.0.0.1:4600 → Flow</span></div>`,
    { from: 'left' },
  );
  film.rise('#need-note', t('need', 0, 0.05), 20);
  film.rise('#need-clip', t('need', 0, 0.65), 60);
  film.rise('#need-address', t('need', 0, 0.7), 40);

  const m = t('map', 0);
  const [first, last] = [place('first'), place('last')];
  const middle = (first.x + last.x) / 2;
  film.scene(
    'map',
    clip(
      'map',
      [
        [m - 0.4, 'map'],
        [t('map', 0, 0.28), 'map', 0.4],
        [t('map', 0, 0.3), 'lit', -0.6],
        [t('map', 0, 0.62), 'lit', 1.4],
        [t('map', 0, 0.63), 'map', 0.5],
        [t('map', 0, 0.75), 'map', 1.3],
        [t('map', 0, 1, 1), 'map', 1.5],
      ],
      [
        [m - 0.4, 0.5, 0.5, 1],
        [m + 0.4, middle, first.y + 0.02, 0.5],
      ],
    ),
    { from: 'up' },
  );

  const b = t('broken', 0);
  const broken = place('broken');
  film.scene(
    'broken',
    clip(
      'broken',
      [
        [b - 0.4, 'broken', -0.6],
        [t('broken', 0, 0.45), 'broken', 0.1],
        [t('broken', 0, 1, 0.4), 'named'],
        [t('broken', 0, 1, 1), 'mended', 0.2],
      ],
      [
        [b - 0.4, 0.5, 0.5, 1],
        [t('broken', 0, 0.35), broken.x - 0.08, 0.24, 0.5],
      ],
    ),
    { from: 'right' },
  );

  const p = t('play', 0);
  film.scene(
    'play',
    `${clip(
      'play',
      [
        [p - 0.4, 'play'],
        [t('play', 0, 0.25), 'playing', -0.2],
        [t('play', 0, 0.5), 'playing', 0.4],
        [t('play', 0, 1, 1.8), 'ordered'],
      ],
      [
        [p - 0.4, 0.5, 0.5, 1],
        [t('play', 0, 0.3), 0.5, 0.52, 0.9],
      ],
    )}`,
    { from: 'up' },
  );

  const a = t('auto', 0);
  film.scene(
    'auto',
    clip(
      'auto',
      [
        [a - 0.4, 'auto', -0.3],
        [t('auto', 0, 0.35), 'auto', 0.6],
        [t('auto', 0, 1, 2.2), 'walked'],
        [t('auto', 1, 0.15), 'path', -0.7],
        [t('auto', 1, 1, 1), 'path', 2],
      ],
      [
        [a - 0.4, 0.5, 0.5, 1],
        [a, place('auto').x - 0.1, place('auto').y, 0.6],
        [t('auto', 0, 0.55), 0.5, 0.5, 1],
        [t('auto', 1, 0.4), middle, first.y + 0.02, 0.5],
      ],
    ) + key('auto-esc', 'Esc', 24, 420),
    { from: 'left' },
  );
  film.pop('#auto-esc', t('auto', 1, 0), -4);

  const h = t('here', 0);
  film.scene(
    'here',
    clip(
      'here',
      [
        [h - 0.4, 'choose'],
        [t('here', 0, 0.55), 'here', -0.3],
        [t('here', 0, 0.9), 'here', 0.6],
        [t('here', 0, 1, 1.8), 'middle'],
      ],
      [
        [h - 0.4, 0.5, 0.5, 1],
        [t('here', 0, 0.5), 0.42, 0.28, 0.56],
        [t('here', 0, 0.86), 0.5, 0.5, 1],
      ],
    ) + `<div class="keys" id="here-keys" style="${at(24, 850)}"><div class="key">Shift</div><div class="key">P</div></div>`,
    { from: 'up' },
  );
  film.pop('#here-keys', t('here', 0, 0.75));

  // The bell is heard where the player starts in the recording.
  const bell = film.place('ring', 'bell');
  const player = film.place('ring', 'player');
  const rings = t('media', 1, 1, 0.1);
  film.scene(
    'media',
    film.clip(
      'media-clip',
      'ring',
      [
        [t('media', 0, 0, -0.4), 'canvas', 0.3],
        [t('media', 0, 0.3), 'still'],
        [t('media', 0, 1), 'still', 2.4],
        [t('media', 1, 0.15), 'open'],
        [t('media', 1, 0.5), 'full'],
        [rings, 'rings'],
        [rings + 2.4, 'rings', 2.4],
      ],
      [
        [t('media', 0, 0, -0.4), 0.5, 0.5, 1],
        [t('media', 0, 0.4), bell.x, bell.y, 0.42],
        [t('media', 1, 0), 0.5, 0.5, 1],
        [t('media', 1, 0.7), player.x, player.y, 0.6],
      ],
    ) + key('media-p', 'P', 24, 420),
    { from: 'right' },
  );
  film.pop('#media-p', t('media', 1, 0.05), -4);
  film.hear('bell.wav', rings);

  const stops = t('stop', 0, 0.3);
  film.scene(
    'stop',
    `${step(2, say('Stop it', 'Tắt Studio'))}
     ${panel(film, 'stop-term', 'terminal', at(130, 330, 'width:1660px;height:270px;font-size:44px'), command(film, 'stop-line', 'dfw studio stop', stops, 0.8) + printed(film, 'stop-out', `<s>${escape(texts.stop)}</s>`, stops + 1.1))}`,
    { blue: true, from: 'left' },
  );

  const studio = '<span class="where studio">Studio</span>';
  end(
    film,
    [
      ['terminal', 'dfw studio start'],
      ['browser', `http://127.0.0.1:4600  → Flow`],
      [studio, say('Play  click through it yourself', 'Play  tự bấm đi thử')],
      [studio, say('Walk by itself  just watch', 'Walk by itself  chỉ ngồi xem')],
      [studio, say('Play from here, Shift P  start at a screen', 'Play from here, Shift P  bắt đầu từ một màn hình')],
      [studio, say('Esc  back to the map · P  the full window', 'Esc  về bản đồ · P  toàn cửa sổ')],
      ['terminal', 'dfw studio stop'],
    ],
    'guide/studio.md',
    say('See the way, before anyone builds it.', 'Thấy rõ đường đi, trước khi bắt tay vào làm.'),
  );
  return t('map', 0, 1, 0.4);
}
