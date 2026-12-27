// Declarative overlays applied to vendored upstream files at build time.
// Every op must apply; a patch that no longer matches upstream fails the build.
// A `replace` op expects its pattern exactly `count` times (1 when it says nothing), so a sentence
// upstream says a second time stops the build instead of staying as it was. `min` is for an op that
// replaces a placeholder wherever it stands.
import fs from 'node:fs';
import path from 'node:path';
import { setKey, dropKeys } from './frontmatter.mjs';

export class OverlayError extends Error {}

export function loadOverlay(repoRoot, id) {
  const file = path.join(repoRoot, 'overlays', `${id}.json`);
  if (!fs.existsSync(file)) return { ops: [] };
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

export function applyOverlay(pluginDir, overlay, repoRoot) {
  const log = [];
  for (const [i, op] of (overlay.ops || []).entries()) {
    const where = `overlay op #${i + 1} (${op.op} ${op.file || ''})`;
    if (!op.why) throw new OverlayError(`${where}: every op needs a "why".`);
    const file = op.file ? path.join(pluginDir, op.file) : null;
    const read = () => {
      if (!fs.existsSync(file)) throw new OverlayError(`${where}: file not found in upstream copy. Review the patch.`);
      return fs.readFileSync(file, 'utf8');
    };
    switch (op.op) {
      case 'description': {
        fs.writeFileSync(file, setKey(read(), 'description', op.value));
        break;
      }
      case 'dropKeys': {
        const r = dropKeys(read(), op.keys);
        if (r.dropped.length !== op.keys.length) {
          throw new OverlayError(
            `${where}: keys not present upstream (${op.keys.filter((k) => !r.dropped.includes(k)).join(', ')}). Upstream may have changed; review the patch.`,
          );
        }
        fs.writeFileSync(file, r.text);
        break;
      }
      case 'replace': {
        const flags = op.flags ?? 'g';
        const re = new RegExp(op.pattern, flags);
        if (op.count !== undefined && op.min !== undefined) throw new OverlayError(`${where}: give count or min, not both.`);
        const exact = op.min === undefined ? (op.count ?? 1) : null;
        if (exact !== null && exact > 1 && !flags.includes('g'))
          throw new OverlayError(`${where}: count ${exact} needs the flag g, or only the first place changes.`);
        const text = read();
        const count = (text.match(new RegExp(op.pattern, flags.includes('g') ? flags : `${flags}g`)) || []).length;
        if (exact === null ? count < op.min : count !== exact)
          throw new OverlayError(
            `${where}: pattern /${op.pattern}/ matched ${count} time(s), expected ${exact ?? `>= ${op.min}`}. Review the patch.`,
          );
        fs.writeFileSync(file, text.replace(re, op.with));
        break;
      }
      case 'delete': {
        for (const p of op.paths) {
          const abs = path.join(pluginDir, p);
          if (!fs.existsSync(abs)) throw new OverlayError(`${where}: ${p} does not exist upstream.`);
          fs.rmSync(abs, { recursive: true });
        }
        break;
      }
      case 'write': {
        const content = op.from ? fs.readFileSync(path.join(repoRoot, op.from), 'utf8') : op.content;
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.writeFileSync(file, content);
        break;
      }
      default:
        throw new OverlayError(`${where}: unknown op.`);
    }
    log.push({
      op: op.op,
      file: op.file || op.paths?.join(','),
      why: op.why,
      files: op.file ? [op.file] : [...op.paths],
      kind: kindOf(op),
    });
  }
  return log;
}

/** What an op did to its file, in plain words (for MODIFICATIONS.md). */
function kindOf(op) {
  if (op.op === 'description') return 'description replaced';
  if (op.op === 'dropKeys') return `frontmatter keys removed (${op.keys.join(', ')})`;
  if (op.op === 'replace') return 'text replaced';
  if (op.op === 'delete') return 'file removed';
  return 'file written by dfw-marketplace';
}
