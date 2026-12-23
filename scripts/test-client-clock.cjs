// The client reads clocks, sets timers and leaves the thread only through gromi-rt
// (trap 47): a direct std or tokio name compiles for a browser and then panics in one.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '../client/src');
const CLOCK = /\b(Instant|SystemTime|UNIX_EPOCH)\b/;

function offences(source) {
  const found = [];
  if (/\btokio::time\b/.test(source)) found.push('tokio::time');
  if (/\btokio::task::spawn_blocking\b/.test(source)) found.push('tokio::task::spawn_blocking');
  if (/\bstd::time::(Instant|SystemTime|UNIX_EPOCH)\b/.test(source)) found.push('std::time clock');
  for (const [statement] of source.matchAll(/\buse std::[^;]*;/g)) {
    const time = statement.match(/\btime::(\{[^}]*\}|\w+)/);
    if (time && CLOCK.test(time[1])) found.push('std clock in a use');
  }
  return found;
}

test('a direct clock or timer name is caught in each shape it is written', () => {
  assert.deepEqual(offences('tokio::time::sleep(d).await;'), ['tokio::time']);
  assert.deepEqual(offences('let t = std::time::Instant::now();'), ['std::time clock']);
  assert.deepEqual(offences('tokio::task::spawn_blocking(work).await'), ['tokio::task::spawn_blocking']);
  assert.deepEqual(offences('gromi_rt::task::spawn_blocking(work).await'), []);
  assert.deepEqual(offences('use std::time::{Duration, Instant};'), ['std clock in a use']);
  assert.deepEqual(offences('use std::{\n    rc::Rc,\n    time::{Duration, SystemTime},\n};'), ['std clock in a use']);
  assert.deepEqual(offences('use std::time::Duration;\nuse gromi_rt::clock::Instant;\nuse std::{rc::Rc, time::Duration};'), []);
});

test('no client source names std\'s clock, tokio\'s timers or its blocking pool', () => {
  const bad = fs.readdirSync(root, { recursive: true, withFileTypes: true })
    .filter(entry => entry.isFile() && entry.name.endsWith('.rs'))
    .map(entry => path.join(entry.parentPath, entry.name))
    .flatMap(file => offences(fs.readFileSync(file, 'utf8')).map(what => path.relative(root, file) + ': ' + what));
  assert.deepEqual(bad, [], 'use gromi_rt::clock, gromi_rt::time and gromi_rt::task');
});
