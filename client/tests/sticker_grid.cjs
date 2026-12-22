const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { test } = require('node:test');
const source = fs.readFileSync(`${__dirname}/../assets/sticker-grid.js`, 'utf8');

function fixture(count, columns) {
  const document = { activeElement: null };
  const search = { name: 'search', focus() { document.activeElement = search; } };
  const tiles = Array.from({ length: count }, (_, i) => {
    const tile = {
      name: i, tabIndex: i === 0 ? 0 : -1,
      getBoundingClientRect: () => ({ top: Math.floor(i / columns) * 100 }),
      focus() { document.activeElement = tile; },
    };
    tile.parentElement = { contains: node => node === tile };
    return tile;
  });
  const grid = { querySelectorAll: () => tiles, closest: () => ({ querySelector: () => search }) };
  document.getElementById = () => grid;
  const press = vm.runInNewContext(`(${source})`, { document });
  return { tiles, press: key => { press('grid', key); return document.activeElement?.name; } };
}

test('Down from the search reaches the grid, and Up from the first row goes back', () => {
  const { press } = fixture(10, 4);
  assert.equal(press('ArrowDown'), 0);
  assert.equal(press('ArrowRight'), 1);
  assert.equal(press('ArrowUp'), 'search');
});

test('arrows follow the columns there are, and stop at the edges', () => {
  const { press, tiles } = fixture(10, 4);
  tiles[3].focus();
  assert.equal(press('ArrowDown'), 7);
  assert.equal(press('ArrowDown'), 9, 'a short last row takes its last tile');
  assert.equal(press('ArrowDown'), 9);
  assert.equal(press('ArrowRight'), 9);
  assert.equal(press('ArrowUp'), 5);
  assert.equal(press('Home'), 0);
  assert.equal(press('ArrowLeft'), 0);
  assert.equal(press('End'), 9);
});

test('one row has nowhere below it', () => {
  const { press, tiles } = fixture(3, 4);
  tiles[1].focus();
  assert.equal(press('ArrowDown'), 1);
  assert.equal(press('ArrowUp'), 'search');
});
