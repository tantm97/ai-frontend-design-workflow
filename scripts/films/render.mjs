// Photographs a film page frame by frame, and mixes its voice and its music.
/* global window */
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { pathToFileURL } from 'node:url';
import { loadPlaywright } from './project.mjs';

const SIZE = { width: 1920, height: 1080 };
const FPS = 30;
const PAGES = 4;
const VOICE_LUFS = -16;
const MUSIC_LUFS = -27;
/** How much softer a sound of the footage is than its file: it stays below the voice. */
const OWN_DB = -9;
/** The part of the music between its silent start and its last notes, and how long its end and its start overlap when it repeats. */
const MUSIC = { from: 2, to: 104, overlap: 4 };
/** Smaller is better and larger; the first one that fits is taken. */
const QUALITIES = [21, 23, 25, 27, 29];
const FFMPEG = process.env.FFMPEG || 'ffmpeg';

function ffmpeg(...args) {
  const done = spawnSync(FFMPEG, ['-hide_banner', '-nostats', '-y', ...args], { encoding: 'utf8' });
  if (done.status !== 0) throw new Error(`ffmpeg failed\n${done.stderr.slice(-2000)}`);
  return done.stderr;
}

/** Seconds of a WAV file. */
export function seconds(file) {
  const found = spawnSync(FFMPEG, ['-hide_banner', '-i', file], { encoding: 'utf8' }).stderr.match(/Duration: (\d+):(\d+):([\d.]+)/);
  if (!found) throw new Error(`no recording ${file}`);
  return Number(found[1]) * 3600 + Number(found[2]) * 60 + Number(found[3]);
}

/** The lines at their cues, equally loud in every film, the sounds of the footage, and the music, which gets softer under the lines. */
export function sound(film, voices, music, target) {
  const cues = [...film.cue];
  const inputs = cues.flatMap(([name]) => ['-i', path.join(voices, `${name}.wav`)]);
  const loud = ffmpeg(...inputs, '-filter_complex', `concat=n=${cues.length}:v=0:a=1,ebur128`, '-f', 'null', '-');
  const gain = VOICE_LUFS - Number([...loud.matchAll(/I:\s+(-[\d.]+) LUFS/g)].at(-1)[1]);
  const form = 'aformat=sample_rates=48000:channel_layouts=stereo';
  const end = film.seconds;
  const rounds = Math.max(2, Math.ceil(end / (MUSIC.to - MUSIC.from - MUSIC.overlap)));
  const songs = Array.from({ length: rounds }, () => ['-ss', `${MUSIC.from}`, '-to', `${MUSIC.to}`, '-i', music]).flat();
  const own = film.sounds.flatMap(({ file }) => ['-i', file]);
  const before = cues.length + rounds;
  const heard = film.sounds.map((_, i) => `[o${i}]`).join('');
  const steps = [
    ...film.sounds.map(({ at }, i) => `[${before + i}]${form},volume=${OWN_DB}dB,adelay=${Math.round(at * 1000)}:all=1[o${i}]`),
    ...cues.map(([, { at }], i) => `[${i}]${form},adelay=${Math.round(at * 1000)}:all=1[v${i}]`),
    `${cues.map((_, i) => `[v${i}]`).join('')}amix=inputs=${cues.length}:normalize=0,volume=${gain}dB,apad=whole_dur=${end},asplit[voice][key]`,
    ...Array.from({ length: rounds }, (_, i) => `[${cues.length + i}]${form}[m${i}]`),
    ...Array.from(
      { length: rounds - 1 },
      (_, i) => `[${i ? `s${i}` : 'm0'}][m${i + 1}]acrossfade=d=${MUSIC.overlap}:c1=qsin:c2=qsin[s${i + 1}]`,
    ),
    `[s${rounds - 1}]atrim=0:${end},loudnorm=I=${MUSIC_LUFS}:TP=-3,aresample=48000,afade=t=in:d=0.8,afade=t=out:st=${end - 2.4}:d=2.4[bed]`,
    '[bed][key]sidechaincompress=threshold=0.03:ratio=4:attack=80:release=800[low]',
    `[voice][low]${heard}amix=inputs=${2 + film.sounds.length}:normalize=0,alimiter=limit=0.8:level=false,atrim=0:${end}[out]`,
  ];
  ffmpeg('-v', 'error', ...inputs, ...songs, ...own, '-filter_complex', steps.join(';'), '-map', '[out]', target);
}

/**
 * The film as an MP4, or only the pictures at `moments`. The first picture is the one at `cover`,
 * because a player shows it before somebody presses play. The pictures go into a nearly lossless
 * file first, and from there into a film that is smaller than `maxBytes`.
 */
export async function render(film, { page, audio, target, cover, moments, maxBytes }) {
  fs.writeFileSync(page, film.html());
  const executablePath = process.env.DFW_BROWSER || process.env.CHROME_PATH || undefined;
  const browser = await loadPlaywright().chromium.launch({ executablePath });
  try {
    const open = async () => {
      const tab = await browser.newPage({ viewport: SIZE });
      tab.on('pageerror', (e) => console.error('film page:', e.message));
      await tab.goto(pathToFileURL(page).href);
      await tab.evaluate(async () => void (await /** @type {any} */ (window).ready));
      const cdp = await tab.context().newCDPSession(tab);
      return async (/** @type {number} */ t) => {
        await tab.evaluate((t) => /** @type {any} */ (window).seek(t), t);
        const { data } = await cdp.send('Page.captureScreenshot', { format: 'jpeg', quality: 94 });
        return Buffer.from(data, 'base64');
      };
    };
    if (moments) {
      const photo = await open();
      for (const t of moments) fs.writeFileSync(path.join(target, `${t.toFixed(1).padStart(5, '0')}.jpg`), await photo(t));
      return;
    }
    const master = `${page}.mkv`;
    const encoder = spawn(
      FFMPEG,
      [
        ...`-v error -y -f image2pipe -framerate ${FPS} -c:v mjpeg -i -`.split(' '),
        ...'-vf scale=out_color_matrix=bt709:out_range=tv,format=yuv420p -c:v libx264 -preset ultrafast -crf 10'.split(' '),
        master,
      ],
      { stdio: ['pipe', 'inherit', 'inherit'] },
    );
    const closed = once(encoder, 'close');
    const photos = await Promise.all(Array.from({ length: PAGES }, open));
    const count = Math.floor(film.seconds * FPS);
    for (let first = 0; first < count; first += PAGES) {
      const frames = photos.slice(0, count - first).map((photo, i) => photo(first + i === 0 ? cover : (first + i) / FPS));
      for (const frame of await Promise.all(frames)) if (!encoder.stdin.write(frame)) await once(encoder.stdin, 'drain');
    }
    encoder.stdin.end();
    const [code] = await closed;
    if (code !== 0) throw new Error(`ffmpeg failed (exit ${code})`);
    for (const quality of QUALITIES) {
      ffmpeg(
        ...['-v', 'error', '-i', master, '-i', audio],
        ...'-map 0:v -map 1:a -colorspace bt709 -color_primaries bt709 -color_trc bt709'.split(' '),
        ...`-c:v libx264 -preset slow -crf ${quality} -tune animation -c:a aac -b:a 128k -movflags +faststart -shortest`.split(' '),
        target,
      );
      if (fs.statSync(target).size < maxBytes) break;
    }
    fs.rmSync(master);
  } finally {
    await browser.close();
  }
}
