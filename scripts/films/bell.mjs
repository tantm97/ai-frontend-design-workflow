// The bell of the shop: a short sound that the example rings on its last screen, made here from sines.
const RATE = 44100;
const SECONDS = 2.2;
/** [times the lowest tone, loudness, seconds until it is at a third]: the tones of a small bell. */
const TONES = [
  [1, 0.5, 0.7],
  [2.76, 0.25, 0.4],
  [5.4, 0.12, 0.2],
];
const LOWEST = 880;
const HEADER = 44;

/** The bell as a WAV file, 16 bits, one channel. */
export function bell() {
  const count = Math.round(RATE * SECONDS);
  const file = Buffer.alloc(HEADER + count * 2);
  file.write('RIFF', 0);
  file.writeUInt32LE(file.length - 8, 4);
  file.write('WAVEfmt ', 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt16LE(1, 20);
  file.writeUInt16LE(1, 22);
  file.writeUInt32LE(RATE, 24);
  file.writeUInt32LE(RATE * 2, 28);
  file.writeUInt16LE(2, 32);
  file.writeUInt16LE(16, 34);
  file.write('data', 36);
  file.writeUInt32LE(count * 2, 40);
  for (let i = 0; i < count; i++) {
    const t = i / RATE;
    const value = TONES.reduce(
      (sum, [times, loud, fade]) => sum + loud * Math.exp(-t / fade) * Math.sin(2 * Math.PI * LOWEST * times * t),
      0,
    );
    file.writeInt16LE(Math.round(value * Math.min(1, t / 0.004) * Math.min(1, (SECONDS - t) / 0.1) * 30000), HEADER + i * 2);
  }
  return file;
}
