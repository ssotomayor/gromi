// The web client in jsdom, one visit: load it, run a flow, save the page's storage.
// Not a browser: it finds what cannot run in a page (a panic, a hang, a refused
// socket), and nothing about how the page looks.
import { JSDOM, VirtualConsole } from 'jsdom';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { webcrypto } from 'node:crypto';
import { TextDecoder, TextEncoder } from 'node:util';
import 'fake-indexeddb/auto';
import * as flows from './flows.mjs';

const [bundle, wasm, flowName] = process.argv.slice(2);
const env = process.env;
const lines = [];
const say = line => { lines.push(line); if (env.SMOKE_VERBOSE) console.log(line); };
const virtualConsole = new VirtualConsole();
for (const level of ['log', 'info', 'warn', 'error', 'debug']) {
  virtualConsole.on(level, (...args) => say(`[${level}] ${args.map(String).join(' ')}`));
}
// jsdom cannot parse the Tailwind 4 sheet and says so once per rule.
virtualConsole.on('jsdomError', error => {
  if (!/Could not parse CSS stylesheet/.test(String(error))) say(`[jsdom] ${error.stack || error}`);
});

const dom = new JSDOM(
  '<!DOCTYPE html><html><head><title>Gromi</title></head><body><div id="main"></div></body></html>',
  { url: env.SMOKE_ORIGIN || 'http://localhost:8080/', pretendToBeVisual: true, runScripts: 'outside-only', virtualConsole },
);
const { window } = dom;
Object.assign(window, { TextDecoder, TextEncoder, Request, Response, Headers, structuredClone });
Object.defineProperty(window, 'crypto', { value: webcrypto, configurable: true });
window.indexedDB = globalThis.indexedDB;
if (env.SMOKE_STORAGE && existsSync(env.SMOKE_STORAGE)) {
  for (const [key, value] of Object.entries(JSON.parse(readFileSync(env.SMOKE_STORAGE, 'utf8')))) {
    window.localStorage.setItem(key, value);
  }
}

// Nothing leaves this machine: loopback is real, a relay is the local one, the rest is refused.
const local = url => /^(wss?|https?):\/\/(127\.0\.0\.1|localhost|\[::1\])[:/]/.test(String(url));
const refused = new Set();
const RealSocket = window.WebSocket;
window.WebSocket = function (url, protocols) {
  if (local(url)) return new RealSocket(url, protocols);
  if (env.SMOKE_RELAY && /^wss:\/\//.test(String(url))) return new RealSocket(env.SMOKE_RELAY, protocols);
  refused.add(`ws ${url}`);
  const target = new window.EventTarget();
  Object.assign(target, { url, readyState: 0, binaryType: 'blob', bufferedAmount: 0, send() {}, close() {},
    onopen: null, onerror: null, onclose: null, onmessage: null });
  setTimeout(() => {
    target.readyState = 3;
    const error = new window.Event('error');
    target.onerror?.(error); target.dispatchEvent(error);
    const close = new window.CloseEvent('close', { code: 1006, reason: '', wasClean: false });
    target.onclose?.(close); target.dispatchEvent(close);
  }, 20);
  return target;
};
Object.assign(window.WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
window.fetch = (input, init) => {
  const url = typeof input === 'string' ? input : input.url;
  if (local(url)) return fetch(input, init);
  refused.add(`fetch ${url}`);
  return Promise.reject(new TypeError('network disabled in the smoke test'));
};
window.matchMedia ??= () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
window.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} };
window.IntersectionObserver ??= class { observe() {} unobserve() {} disconnect() {} };
if (!window.navigator.clipboard) {
  Object.defineProperty(window.navigator, 'clipboard', { value: { writeText: async () => {} } });
}
window.addEventListener('error', event => say(`[uncaught] ${event.error?.stack || event.message}`));
window.addEventListener('unhandledrejection', event => say(`[rejection] ${event.reason?.stack || event.reason}`));
process.on('unhandledRejection', reason => say(`[node rejection] ${reason?.stack || reason}`));
process.on('uncaughtException', error => say(`[node uncaught] ${error?.stack || error}`));

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const page = {
  window,
  sleep,
  env,
  text() {
    const main = window.document.getElementById('main').cloneNode(true);
    for (const node of main.querySelectorAll('style, script')) node.remove();
    return main.textContent.replace(/\s+/g, ' ').trim();
  },
  storageKeys: () => Object.keys(window.localStorage),
  find(what) {
    const all = [...window.document.querySelectorAll('button, a, [role=button], label, option, [aria-label], [title]')];
    const label = el => el.getAttribute('aria-label') || el.getAttribute('title') || '';
    return all.find(el => label(el) === what)
      || all.find(el => el.textContent.replace(/\s+/g, ' ').includes(what) || label(el).includes(what));
  },
  async click(what) {
    const el = page.find(what);
    if (!el) throw new Error(`nothing to click: ${what}`);
    el.click();
    await sleep(150);
  },
  async type(target, value) {
    const el = typeof target === 'string' ? window.document.querySelector(target) : target;
    if (!el) throw new Error(`nothing to type into: ${target}`);
    el.value = value;
    el.dispatchEvent(new window.Event('input', { bubbles: true }));
    await sleep(100);
  },
  async press(el, key) {
    el.dispatchEvent(new window.KeyboardEvent('keydown', { key, code: key, bubbles: true, cancelable: true }));
    await sleep(200);
  },
  async submit(selector = 'form') {
    const el = window.document.querySelector(selector);
    if (!el) throw new Error(`no form: ${selector}`);
    el.dispatchEvent(new window.Event('submit', { bubbles: true, cancelable: true }));
    await sleep(150);
  },
  // The composer is a contenteditable its own script reads (trap 34).
  async compose(text) {
    const el = window.document.querySelector('[id^=dxf-composer]');
    if (!el) throw new Error('no composer');
    el.focus();
    el.textContent = text;
    const range = window.document.createRange();
    range.selectNodeContents(el);
    range.collapse(false);
    const selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    el.dispatchEvent(new window.InputEvent('input', { bubbles: true, inputType: 'insertText', data: text }));
    await sleep(300);
    await page.press(el, 'Enter');
  },
  async until(what, timeout = 30000) {
    const started = Date.now();
    while (Date.now() - started < timeout) {
      if (typeof what === 'function' ? what() : page.text().includes(what)) return;
      await sleep(250);
    }
    throw new Error(`timed out waiting for: ${what}\n  page: ${page.text().slice(0, 600)}`);
  },
  expect(condition, what) {
    if (!condition) throw new Error(`${what}\n  page: ${page.text().slice(0, 600)}`);
  },
};

let failure = null;
try {
  flows.setup[flowName]?.(page);
  window.eval(readFileSync(bundle, 'utf8'));
  window.__wasm = readFileSync(wasm);
  // The options object must be the page's own: wasm-bindgen checks its prototype.
  await window.eval('__gromi({ module_or_path: __wasm })');
  await sleep(1000);
  await flows[flowName](page);
} catch (error) {
  failure = error?.message || String(error);
}
const panicked = lines.find(line => /panicked at|RuntimeError: unreachable/.test(line));
if (!failure && panicked) failure = `the page panicked: ${panicked}`;

if (env.SMOKE_STORAGE) {
  writeFileSync(env.SMOKE_STORAGE, JSON.stringify(Object.fromEntries(Object.entries(window.localStorage))));
}
if (failure) {
  console.log(lines.filter(line => !/^\s+at /.test(line)).slice(-40).join('\n'));
  console.log(`refused: ${[...refused].join(' | ') || 'nothing'}`);
  console.log(`FAILED ${flowName}: ${failure}`);
}
process.exit(failure ? 1 : 0);
