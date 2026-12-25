// The host text table has two homes: native/src/core/host.rs (the binary renders the MCP guide
// with it) and scripts/lib/host.mjs (the build renders every host plugin with it). This suite
// renders every file of core/workflow for every host with both and fails when they differ, so the
// two cannot drift. Nothing is recorded: the build's renderer is the reference.
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { HOSTS, renderText } from '../../scripts/lib/host.mjs';
import { REPO, nativeBinary, skipReason } from './harness.mjs';

const WORKFLOW = path.join(REPO, 'core', 'workflow');

function markdownFiles(dir) {
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .flatMap((e) => (e.isDirectory() ? markdownFiles(path.join(dir, e.name)) : e.name.endsWith('.md') ? [path.join(dir, e.name)] : []))
    .sort();
}

/**
 * What the binary prints for the text in `file`. The file itself is its stdin: with `input:`, node
 * now and then (about 1 of 50,000 starts on macOS) never closes the pipe, and `spawnSync` waits
 * for ever. The limit is for a wait of another cause: then the test says so.
 */
function rendered(file, host) {
  const stdin = fs.openSync(file);
  try {
    const r = spawnSync(nativeBinary(), ['__debug', 'host-render', host], {
      stdio: [stdin, 'pipe', 'pipe'],
      encoding: 'utf8',
      maxBuffer: 16 << 20,
      timeout: 60_000,
    });
    if (r.error) throw r.error;
    assert.equal(r.status, 0, r.stderr);
    return r.stdout;
  } finally {
    fs.closeSync(stdin);
  }
}

describe('host text: the build and the binary render the same', { skip: skipReason() }, () => {
  const files = markdownFiles(WORKFLOW);

  test('every workflow file, for every host with text', () => {
    assert.ok(files.length > 20, 'the workflow files are found');
    for (const host of Object.keys(HOSTS)) {
      for (const file of files) {
        const text = fs.readFileSync(file, 'utf8');
        // __debug host-render prints the text and a newline.
        assert.equal(rendered(file, host), `${renderText(text, host)}\n`, `${host}: ${path.relative(REPO, file)}`);
      }
    }
  });

  test('the placeholders and blocks the files do not use yet', () => {
    const text = `${Object.keys(HOSTS.claude.text)
      .map((k) => `${k}: {{${k}}}`)
      .join('\n')}\n<!-- host:claude -->a<!-- /host -->\n<!--host:copilot,mcp-->\nb\n<!--/host-->\n\`impeccable:impeccable\` {{UNKNOWN}}\n`;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-host-text-'));
    try {
      const file = path.join(dir, 'text.md');
      fs.writeFileSync(file, text);
      for (const host of Object.keys(HOSTS)) assert.equal(rendered(file, host), `${renderText(text, host)}\n`, host);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
