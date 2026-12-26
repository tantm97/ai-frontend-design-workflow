// The music of the films: "Frozen Ripples" by cookies+policy, CC0 1.0 (its page is named in make.mjs).
import { createHash } from 'node:crypto';
import fs from 'node:fs';

const MUSIC = 'https://cdn.freesound.org/previews/572/572447_10713160-hq.mp3';
const SHA256 = '7333b87d26a57bb6f0579bb2e563c019a4edc462b779b336507a1c29ec0401d2';

function check(bytes, from, advice = '') {
  if (createHash('sha256').update(bytes).digest('hex') !== SHA256)
    throw new Error(`${from} is not the file that the films were made with${advice}`);
}

/** The music at `file`: fetched when it is not there, and compared with its checksum in every run. */
export async function music(file) {
  if (fs.existsSync(file)) {
    check(fs.readFileSync(file), file, '. Delete it, and it is fetched again.');
    return file;
  }
  const answer = await fetch(MUSIC);
  if (!answer.ok) throw new Error(`${MUSIC} answered ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  check(bytes, MUSIC);
  fs.writeFileSync(file, bytes);
  return file;
}
