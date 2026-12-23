// run.mjs <wasm-bindgen out dir> <gateway ws url>: every visit in order, each its own
// process, since a page that hangs has to be killed from outside.
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildSync } from 'esbuild';
import { startRelay } from './relay.mjs';

const [glue, gateway] = process.argv.slice(2);
if (!glue || !gateway) {
  console.error('usage: run.mjs <wasm-bindgen out dir> <gateway ws url>');
  process.exit(2);
}
const here = fileURLToPath(new URL('.', import.meta.url));
const work = mkdtempSync(join(tmpdir(), 'gromi-web-smoke-'));
const entry = join(work, 'entry.js');
const bundle = join(work, 'bundle.js');
writeFileSync(entry, `import init from ${JSON.stringify(join(glue, 'gromi.js'))};\nwindow.__gromi = init;\n`);
buildSync({ entryPoints: [entry], bundle: true, format: 'iife', outfile: bundle, logLevel: 'error' });

const relayPort = 19100 + Math.floor(Math.random() * 400);
const relay = startRelay(relayPort);
const LIMIT_MS = 180000;
let failed = 0;
const only = process.env.SMOKE_ONLY;

// Not spawnSync: the relay lives in this process and has to keep answering.
function visit(flow, storage, extra = {}) {
  if (only && only !== flow) return Promise.resolve(false);
  const started = Date.now();
  // --trace-sigint: a page spinning in wasm says where when the limit interrupts it.
  const child = spawn(process.execPath, ['--trace-sigint', '--stack-trace-limit=40', join(here, 'page.mjs'), bundle, join(glue, 'gromi_bg.wasm'), flow], {
    env: { ...process.env, SMOKE_STORAGE: join(work, `${storage}.json`), SMOKE_RELAY: `ws://127.0.0.1:${relayPort}`, SMOKE_SERVER: gateway, ...extra },
  });
  let out = '', err = '', hung = false;
  child.stdout.on('data', chunk => { out += chunk; });
  child.stderr.on('data', chunk => { err += chunk; });
  const limit = setTimeout(() => { hung = true; child.kill('SIGINT'); }, LIMIT_MS);
  return new Promise(resolve => child.on('close', status => {
    clearTimeout(limit);
    const seconds = ((Date.now() - started) / 1000).toFixed(1);
    if (status === 0) {
      console.log(`ok   ${flow} (${seconds}s)`);
      return resolve(true);
    }
    failed += 1;
    console.log(`FAIL ${flow} (${seconds}s)${hung ? `: no answer in ${LIMIT_MS / 1000}s` : ''}`);
    const where = hung ? err.split('\n').filter(line => /wasm/.test(line)).slice(0, 25).join('\n') : err;
    console.log(`${out}${where}`.trim().replace(/^/gm, '     '));
    resolve(false);
  }));
}

function expect(condition, what) {
  if (condition) return console.log(`ok   ${what}`);
  failed += 1;
  console.log(`FAIL ${what}`);
}

if (await visit('firstVisit', 'one')) {
  await visit('returnVisit', 'one');
  await visit('forgotten', 'one');
}
await visit('server', 'two');
await visit('voice', 'three');
if (await visit('dmListen', 'bob')) {
  const stored = Object.keys(JSON.parse(readFileSync(join(work, 'bob.json'), 'utf8')));
  const bob = stored.map(key => key.match(/\/identities\/([0-9a-f]{64})\.json$/)?.[1]).find(Boolean);
  expect(relay.held().some(event => event.kind === 10050 && event.pubkey === bob), 'the page published its DM relay list');
  if (bob && await visit('dmWrite', 'alice', { SMOKE_PEER: bob })) {
    const wraps = relay.held().filter(event => event.kind === 1059);
    expect(wraps.some(event => event.tags.some(tag => tag[0] === 'p' && tag[1] === bob)), 'a gift wrap addressed to the reader reached the relay');
    expect(wraps.every(event => !JSON.stringify(event).includes('hello over a relay')), 'no gift wrap carries the message in the clear');
    await visit('dmRead', 'bob');
  }
}
if (await visit('pictureOwner', 'painter')) {
  const file = join(work, 'painter.json');
  const key = JSON.parse(readFileSync(file, 'utf8'));
  const owner = Object.keys(key).map(name => name.match(/\/identities\/([0-9a-f]{64})\.json$/)?.[1]).find(Boolean);
  const png = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';
  const profile = { version: 1, profile: { avatar: png, banner: png, bio: 'paints', name: 'painter', updated_at: 1700000000000 } };
  const slot = `gromi-file:/gromi/profiles/${owner}.json`;
  writeFileSync(join(work, 'whole.json'), JSON.stringify({ ...key, [slot]: `t${JSON.stringify(profile)}` }));
  delete key[slot];
  for (const name of ['elsewhere', 'unsynced']) writeFileSync(join(work, `${name}.json`), JSON.stringify(key));

  // Uploads are refused here, so the relay holds this profile without its pictures.
  await visit('pictureShown', 'whole');
  const nothingSynced = startRelay(relayPort + 400);
  await visit('pictureShown', 'unsynced', { SMOKE_RELAY: `ws://127.0.0.1:${relayPort + 400}` });
  nothingSynced.close();
  await visit('pictureShown', 'elsewhere');
}
relay.close();
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);
