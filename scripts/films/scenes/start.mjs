// The first run: from nothing to the first screens in the Studio.
import { escape } from '../kit.mjs';
import { at, command, end, panel, printed, said, step, TICK, title } from './parts.mjs';

export const DOCUMENT = 'https://github.com/tantm97/ai-frontend-design-workflow/raw/main/scripts/films/shop/docs/prd.md';
/** The first prompt, as the README has it. */
export const prompt = (film) =>
  film.say(
    '/dfw Design an app where the guests of a bakery order bread for tomorrow. The requirements are in docs/prd.md.',
    '/dfw Thiết kế một app để khách của tiệm bánh đặt bánh cho ngày mai. Yêu cầu nằm trong docs/prd.md.',
  );

/** Those lines of an output that hold one of `words`; what is left out between them is an ellipsis. */
const some = (text, ...words) =>
  words.map((word) => {
    const line = text.split('\n').find((l) => l.includes(word));
    if (!line) throw new Error(`no line with ${word}`);
    return line.trim();
  });

export function start(film) {
  const { say, texts } = film;
  const t = film.at;
  const { install } = texts.commands;

  title(
    film,
    'what',
    say('Your first design with dfw', 'Bản thiết kế đầu tiên với dfw'),
    say('The example: Morning Loaf, an invented bakery', 'Ví dụ: Morning Loaf, một tiệm bánh tưởng tượng'),
    ['breads', 'pickup'],
  );

  // What must be there, and how to ask.
  const needs = [
    say('Claude Code, with a subscription', 'Claude Code, có gói thuê bao'),
    'git',
    'Python 3',
    say('Chrome, Edge or Chromium', 'Chrome, Edge hoặc Chromium'),
  ];
  const tools = ['claude', 'git', 'python3'];
  film.scene(
    'need',
    `${step('?', say('What you need', 'Bạn cần có'))}
     ${needs.map((n, i) => `<div class="tick" id="need${i}" style="${at(130, 190 + i * 130, 'font-size:44px')}">${TICK}<span>${n}</span></div>`).join('')}
     ${panel(
       film,
       'versions',
       'terminal',
       at(960, 170, 'width:850px;height:560px'),
       tools
         .map((tool, i) => {
           const from = t('need', 1, 0.1 + i * 0.25);
           return (
             command(film, `version${i}`, `${tool} --version`, from, 0.5) +
             printed(film, `version${i}-out`, `<s>${escape(texts[tool])}</s>\n `, from + 0.6)
           );
         })
         .join(''),
       '~',
     )}
     <div class="note" id="need-copilot" style="${at(130, 770, 'font-size:36px;width:1680px')}">${say('GitHub Copilot CLI instead of Claude Code works too.', 'Dùng GitHub Copilot CLI thay cho Claude Code cũng được.')}</div>`,
    { from: 'left' },
  );
  needs.forEach((_, i) => film.rise(`#need${i}`, t('need', 0, 0.2 + i * 0.2), 30));
  film.rise('#need-copilot', t('need', 0, 1), 20);

  // The installer.
  const [hosts, plugins, done] = some(texts.install, 'Hosts:', 'Claude Code plugins', 'Done.');
  film.scene(
    'install',
    `${step(1, say('Install', 'Cài đặt'))}
     ${panel(
       film,
       'installer',
       'terminal',
       at(70, 130, 'width:1780px;height:655px;font-size:31px'),
       command(film, 'install-line', install, t('install', 0, 0.1), 1.4) +
         printed(film, 'install-out', `\n${escape(hosts)}\n…\n${escape(plugins)}\n…`, t('install', 1, 0.1)) +
         printed(film, 'install-done', `\n<s>${escape(done)}</s>`, t('install', 1, 0.75)),
       '~',
     )}
     <div class="note" id="windows" style="${at(110, 800, 'font-size:34px;width:1700px')}">${say('It is one line, for macOS and Linux. On Windows: the same in Git Bash.', 'Đây là một dòng, cho macOS và Linux. Trên Windows: chạy nó trong Git Bash.')}</div>
     <div class="note" id="copilot" style="${at(110, 858, 'font-size:34px;width:1700px')}">${say('GitHub Copilot: the same line. It adds dfw to whichever is installed.', 'GitHub Copilot: cùng dòng này. dfw được thêm vào công cụ nào có trên máy.')}</div>`,
    { blue: true, from: 'up' },
  );
  film.rise('#windows', t('install', 0, 0.9), 20);
  film.rise('#copilot', t('install', 2, 0), 20);

  // The doctor.
  const checked = some(texts.doctor, 'python3', 'ok   git', 'browser for', 'host Claude Code', 'host GitHub Copilot').map((l) =>
    l.replace(/; its hooks.*/, ''),
  );
  film.scene(
    'doctor',
    `${step(2, say('Check', 'Kiểm tra'))}
     ${panel(
       film,
       'doctor-term',
       'terminal',
       at(70, 130, 'width:1780px;height:470px;font-size:32px'),
       command(film, 'doctor-line', 'dfw doctor', t('doctor', 0, 0.15), 0.6) +
         printed(film, 'doctor-out', `${checked.map((l) => `<s>ok</s>${escape(l.slice(2))}`).join('\n')}\n…`, t('doctor', 0, 0.55)),
       '~',
     )}
     ${panel(film, 'path', 'terminal', at(70, 640, 'width:1780px;height:220px;font-size:36px'), `<em>command not found: dfw</em>\n${command(film, 'path-line', 'export PATH="$HOME/.local/bin:$PATH"', t('doctor', 1, 0.35), 1)}`, '~')}`,
    { from: 'right' },
  );
  film.rise('#path', t('doctor', 1, 0, -0.1), 60);

  // The project of the example.
  const get = t('project', 1, 0);
  film.scene(
    'project',
    `${step(3, say('A project', 'Tạo dự án'))}
     ${panel(
       film,
       'project-term',
       'terminal',
       at(70, 130, 'width:1780px;height:400px;font-size:29px'),
       command(film, 'make', 'mkdir morning-loaf && cd morning-loaf', t('project', 0, 0.1), 1) +
         command(film, 'init', 'git init', t('project', 0, 0.75), 0.4) +
         printed(
           film,
           'fetch',
           `\n${command(film, 'fetch-line', 'curl -fsSL --create-dirs -o docs/prd.md \\', get, 0.8)}<b>  ${film.typed('fetch-url', DOCUMENT, get + 0.8, 1)}</b>`,
           get,
         ),
       '~',
     )}
     <div class="paper" id="page" style="${at(420, 575, 'width:1080px;height:345px;padding:34px 50px;overflow:hidden')}"><div class="mono" style="font-size:26px;margin-bottom:12px">docs/prd.md</div><h3 style="font-size:40px;margin-bottom:14px">Morning Loaf: order bread for tomorrow</h3><p>Morning Loaf is a small bakery. People come early, and the bread they want is often gone. They want to order the evening before and pick it up in the morning.</p></div>`,
    { blue: true, from: 'up' },
  );
  film.move('#page', get + 1.9, 0.8, { translate: '0 600px' }, { translate: '0 0' });

  // The first prompt.
  const type = t('prompt', 1, 0);
  film.scene(
    'prompt',
    `${step(4, say('Say what you want', 'Nói điều bạn muốn'))}
     ${panel(film, 'claude-term', 'terminal', at(70, 130, 'width:1780px;height:170px;font-size:38px'), command(film, 'claude-line', 'claude', t('prompt', 0, 0.2), 0.4))}
     ${panel(film, 'claude-window', 'claude', at(70, 350, 'width:1780px;height:370px;font-size:44px'), said(film, 'first-prompt', prompt(film), type, 2.6))}
     <div class="note" id="prompt-copilot" style="${at(110, 770, 'font-size:36px;width:1700px')}">${say('In GitHub Copilot: start copilot, and type the same without /dfw.', 'Với GitHub Copilot: chạy copilot, rồi gõ câu này mà không có /dfw.')}</div>`,
    { from: 'left' },
  );
  film.rise('#claude-window', t('prompt', 0, 0.6), 60);
  film.rise('#prompt-copilot', type + 3, 20);

  // The questions, and the project that dfw makes.
  const rows = [
    [say('Language', 'Ngôn ngữ'), say('The one you type in: English', 'Là thứ tiếng bạn gõ: tiếng Việt')],
    [say('Where do you review?', 'Xem thiết kế ở đâu?'), say('In the Studio of dfw', 'Trong Studio của dfw')],
    [say('Brand?', 'Thương hiệu?'), say('The name, no logo yet. Warm and plain.', 'Có tên, chưa có logo. Ấm áp, mộc mạc.')],
  ];
  film.scene(
    'answer',
    `${step(5, say('Answer', 'Trả lời'))}
     ${rows.map(([q, a], i) => `<div class="row" id="reply${i}" style="${at(130, 135 + i * 128, 'width:1660px;grid-template-columns:480px 1fr')}"><strong>${q}</strong><span>${a}</span></div>`).join('')}
     ${panel(
       film,
       'setup',
       'claude',
       at(130, 545, 'width:1660px;height:365px;font-size:31px'),
       `<u>●</u> <b>dfw init --mode design --product "Morning Loaf" --from docs/prd.md</b>\n${escape(texts.init.split('\n').slice(0, 4).join('\n'))}`,
     )}`,
    { blue: true, from: 'right' },
  );
  rows.forEach((_, i) => film.rise(`#reply${i}`, t('answer', 0, 0.15 + i * 0.25), 40));
  film.rise('#setup', t('answer', 1, 0), 80);

  // The Studio.
  const go = t('look', 0, 0, -0.3);
  film.scene(
    'look',
    `${step(6, say('Open the link', 'Mở liên kết'))}<div class="tag mono" id="address" style="${at(1190, 36, 'font-size:36px')}">http://127.0.0.1:4600</div>
     ${film.clip(
       'look-clip',
       'ideas',
       [
         [go, 'open', 0.3],
         [t('look', 0, 1), 'open', 1.4],
         [t('look', 1, 0.3), 'cards'],
         [t('look', 1, 1, 1.4), 'recommended', 1],
       ],
       [[go, 0.5, 0.5, 1]],
       at(240, 120, 'width:1440px;height:810px'),
     )}`,
    { from: 'up' },
  );
  film.pop('#address', t('look', 0, 0.3));

  // Stop, and go on another day.
  const again = t('stop', 1, 0.6);
  film.scene(
    'stop',
    `${step(7, say('Stop, and go on', 'Tắt, và làm tiếp'))}
     ${panel(
       film,
       'stop-term',
       'terminal',
       at(130, 200, 'width:1660px;height:520px;font-size:40px'),
       command(film, 'stop-line', 'dfw studio stop', t('stop', 0, 0.3), 0.7) +
         printed(film, 'stop-out', `<s>${escape(texts.stop)}</s>\n `, t('stop', 0, 0.3, 0.9)) +
         command(film, 'start-line', 'dfw studio start', again, 0.7) +
         printed(film, 'start-out', `<s>${escape(texts.studio)}</s>`, again + 0.9),
     )}
     <div class="note" id="claude-again" style="${at(134, 770, 'font-size:38px;width:1650px')}">${say('Then open Claude Code in the same folder, and type: /dfw continue', 'Rồi mở Claude Code trong thư mục đó, và gõ: /dfw làm tiếp')}</div>`,
    { blue: true, from: 'left' },
  );
  film.rise('#claude-again', again + 1.4, 20);

  // A new version, on a machine that has an older one.
  const [removed] = some(texts.update, 'Removed the older dfw');
  film.scene(
    'update',
    `${step(8, say('Update', 'Cập nhật'))}
     ${panel(
       film,
       'update-term',
       'terminal',
       at(70, 150, 'width:1780px;height:320px;font-size:31px'),
       command(film, 'update-line', install, t('update', 0, 0.05), 1.2) +
         printed(film, 'update-out', `…\n<s>${escape(removed)}</s>`, t('update', 1, 0.1)),
       '~',
     )}
     <div class="note" id="restart" style="${at(110, 500, 'width:1700px')}">${say('Then restart Claude Code.', 'Rồi khởi động lại Claude Code.')}</div>
     ${panel(film, 'update-doctor', 'terminal', at(70, 620, 'width:1780px;height:190px;font-size:38px'), command(film, 'doctor-again', 'dfw doctor', t('update', 0, 0.8), 0.5), '~')}`,
    { from: 'up' },
  );
  film.rise('#restart', t('update', 0, 0.45), 30);
  film.rise('#update-doctor', t('update', 0, 0.68), 40);

  end(
    film,
    [
      ['terminal', install],
      ['terminal', 'dfw doctor'],
      ['terminal', 'mkdir morning-loaf && cd morning-loaf && git init'],
      ['terminal', `curl -fsSL --create-dirs -o docs/prd.md \\\n  ${DOCUMENT}`],
      ['terminal', 'claude'],
      ['claude', prompt(film)],
      ['browser', 'http://127.0.0.1:4600'],
      ['terminal', 'dfw studio stop'],
    ],
    'guide/install.md',
    undefined,
    25,
  );
  return t('what', 1, 0.5);
}
