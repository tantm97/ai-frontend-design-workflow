#!/usr/bin/env node
// Makes the films of the README again: scenes, a voice, captions and music.
//
//   node scripts/films/make.mjs [<film>[.<language>] ...] --voice DIR --out DIR [options]
//
// A film is one MP4, <film>.<language>.mp4: start, overview, ideas, studio, flow and after, in English (en) for the
// README and in Vietnamese (vi). The films are not in git, because GitHub plays a video only when it
// was attached to a comment or a description: attach it there, and put its address on a line of its
// own in the README. After a change of the Studio or of a command that a film shows, make them again,
// and watch and hear each one before you attach it.
//
//   --voice DIR          the recordings: DIR/<film>.<language>/<scene>-<line>.wav, 0 is the first line
//   --speak en=PYTHON    speak the lines first, with a Python that has the engine (also vi=PYTHON); a
//                        recording whose words did not change is kept
//   --kokoro DIR         kokoro.onnx and voices.bin of the English voice
//   --out DIR            the films go here
//   --work DIR           keep the footage, the pages and the sound here; footage that is there is used again
//   --voices-only        speak, and stop there
//   --stills             no film: one picture of every second, in DIR/<film>.<language>/ below --out
//
// Files: lines.json (what is said), scenes/ (what is seen, a file a film), kit.mjs and page.css (the page of a
// film), footage.mjs, hand.mjs and project.mjs (the recordings, made with the real dfw), render.mjs,
// speak.py, shop/ and ideas/ (the example, an invented bakery), bell.mjs (the sound that it makes).
//
// From outside, nothing of it is in this repository:
// - Claude Code and GitHub Copilot CLI, git and Python 3: the first film installs dfw with the line of the
//   README, in a home folder of its own that is removed again. Port 3000 must be free.
// - dfw: a built binary ($DFW_BIN, else native/target/debug/dfw).
// - Playwright (Apache-2.0), found as scripts/demo-gif.mjs finds it, with its Chromium or the Chrome
//   in $DFW_BROWSER or $CHROME_PATH.
// - ffmpeg (LGPL or GPL, by its build) with libx264: $FFMPEG, else the one on PATH.
// - The English voice: kokoro-onnx (MIT) with the model Kokoro-82M (Apache-2.0), voice af_heart.
//     python3 -m venv en && en/bin/pip install kokoro-onnx==0.6.1 soundfile
//     (Python 3.10 to 3.13; a newer one works with `pip install --ignore-requires-python`)
//     The model is kokoro-v1.0.onnx and voices-v1.0.bin of
//     https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0
// - The Vietnamese voice: VieNeu-TTS (Apache-2.0), voice "Thục Đoan".
//     python3 -m venv vi && vi/bin/pip install vieneu==3.9.1 soundfile
//   Both voices run on your machine; nothing that is said leaves it.
// - The fonts Bricolage Grotesque and JetBrains Mono (SIL OFL 1.1), from Google Fonts at render time.
// - The music: "Frozen Ripples" by cookies+policy, https://freesound.org/people/cookies+policy/sounds/572447,
//   CC0 1.0 (public domain). It is fetched once and compared with its checksum in every run (music.mjs).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { record } from './footage.mjs';
import { Film } from './kit.mjs';
import { music } from './music.mjs';
import { render, seconds, sound } from './render.mjs';
import * as scenes from './scenes.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const LINES = JSON.parse(fs.readFileSync(path.join(HERE, 'lines.json'), 'utf8'));
const LANGUAGES = ['en', 'vi'];
/** What GitHub takes as an attachment on every plan. */
const MAX_BYTES = 10_000_000;

const fail = (/** @type {string} */ message) => {
  console.error(`films: ${message}`);
  process.exit(1);
};

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    voice: { type: 'string' },
    speak: { type: 'string', multiple: true, default: [] },
    kokoro: { type: 'string' },
    out: { type: 'string' },
    work: { type: 'string' },
    stills: { type: 'boolean', default: false },
    'voices-only': { type: 'boolean', default: false },
  },
});
const all = Object.keys(LINES).flatMap((film) => LANGUAGES.map((language) => `${film}.${language}`));
const unknown = positionals.filter((p) => !all.some((name) => name === p || name.startsWith(`${p}.`)));
if (unknown.length) fail(`no film ${unknown.join(', ')}: there are ${all.join(', ')}`);
if (!values.voice || !values.out) fail('--voice DIR and --out DIR are needed; the head of this script explains them');
const chosen = all.filter((name) => !positionals.length || positionals.some((p) => name === p || name.startsWith(`${p}.`)));
const voice = path.resolve(values.voice);
const out = path.resolve(values.out);
const work = values.work ? path.resolve(values.work) : fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-films-work-'));
fs.mkdirSync(out, { recursive: true });
fs.mkdirSync(work, { recursive: true });

/** Speak the lines of a film. A recording whose words did not change is kept: words.json says what each one says. */
function speak(/** @type {string} */ name, /** @type {string} */ python) {
  const [film, language] = name.split('.');
  const folder = path.join(voice, name);
  const list = path.join(folder, 'words.json');
  const spoken = fs.existsSync(list) ? JSON.parse(fs.readFileSync(list, 'utf8')) : {};
  /** @type {Record<string, string>} */
  const words = Object.fromEntries(
    Object.entries(LINES[film]).flatMap(([scene, said]) =>
      said.map((/** @type {any} */ line, /** @type {number} */ i) => [`${scene}-${i}`, line.spoken?.[language] ?? line[language]]),
    ),
  );
  const lines = Object.entries(words).filter(([id, text]) => spoken[id] !== text || !fs.existsSync(path.join(folder, `${id}.wav`)));
  if (!lines.length) return;
  const args = [path.join(HERE, 'speak.py'), language, folder, ...(values.kokoro ? [path.resolve(values.kokoro)] : [])];
  const done = spawnSync(python, args, { input: JSON.stringify(lines), encoding: 'utf8' });
  if (done.status !== 0) fail(`the voice of ${name} failed\n${done.error ?? done.stderr.slice(-2000)}`);
  fs.writeFileSync(list, JSON.stringify(words, null, 2));
}

for (const one of values.speak) {
  const [language, python] = one.split(/=(.*)/s);
  if (!LANGUAGES.includes(language) || !python) fail('--speak is en=PYTHON or vi=PYTHON');
  for (const name of chosen.filter((n) => n.endsWith(`.${language}`))) speak(name, python);
}
if (values['voices-only']) process.exit(0);
const footage = path.join(work, 'footage');
if (!fs.existsSync(path.join(footage, 'texts.json'))) await record(footage);
for (const name of chosen) {
  const [id, language] = name.split('.');
  const recordings = path.join(voice, name);
  const film = new Film(language, LINES[id], (scene, line) => seconds(path.join(recordings, `${scene}-${line}.wav`)), footage);
  const cover = scenes[id](film);
  const page = path.join(work, `${name}.html`);
  if (values.stills) {
    const target = path.join(out, name);
    fs.mkdirSync(target, { recursive: true });
    await render(film, { page, target, cover, moments: Array.from({ length: Math.ceil(film.seconds) }, (_, i) => i + 0.5) });
    console.log(`${name}: ${film.seconds.toFixed(1)} s, stills in ${target}`);
    continue;
  }
  const audio = path.join(work, `${name}.wav`);
  const target = path.join(out, `${name}.mp4`);
  const song = await music(path.join(work, 'music.mp3')).catch((e) => fail(e.message));
  sound(film, recordings, song, audio);
  await render(film, { page, audio, target, cover, maxBytes: MAX_BYTES });
  const bytes = fs.statSync(target).size;
  console.log(`${path.basename(target)}: ${film.seconds.toFixed(1)} s, ${(bytes / 1e6).toFixed(1)} MB`);
  if (bytes > MAX_BYTES) fail(`${name} is larger than GitHub takes (${MAX_BYTES} bytes)`);
}
if (!values.work) fs.rmSync(work, { recursive: true, force: true });
