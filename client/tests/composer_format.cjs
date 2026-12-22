const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { test } = require('node:test');
const format = vm.runInNewContext(fs.readFileSync(`${__dirname}/../assets/composer-format.js`, 'utf8'));

// A caret is one `¦`, a selection the text between two.
const read = marked => {
  const [a, b, c] = marked.split('¦');
  return c === undefined ? [a + b, a.length, a.length] : [a + b + c, a.length, a.length + b.length];
};
const write = (text, start, end) => start === end
  ? `${text.slice(0, start)}¦${text.slice(start)}`
  : `${text.slice(0, start)}¦${text.slice(start, end)}¦${text.slice(end)}`;
const lit = (marked, markdown = false) => [...format.active(...read(marked), markdown)].join(' ');
const press = (marked, kind, markdown = false) => {
  const [text, start, end] = read(marked);
  const done = format.toggle(text, start, end, kind, markdown);
  if (!done) return null;
  let out = text;
  for (const { at, remove, insert } of [...done.edits].reverse()) out = out.slice(0, at) + insert + out.slice(at + remove);
  return write(out, done.start, done.end);
};
const all = cases => { for (const [marked, expected, markdown] of cases) assert.equal(lit(marked, markdown), expected, marked); };

test('a caret or a selection inside a pair of marks is in that format', () => {
  all([
    ['a **bo¦ld** b', 'b'], ['a **¦bold¦** b', 'b'], ['a *i¦t* b', 'i'], ['a _i¦t_ b', 'i'],
    ['__u¦n__', 'u'], ['~~s¦t~~', 's'], ['||h¦id||', 'spoiler'],
    ['a¦ **bold** b', ''], ['a ¦**bold** b', ''], ['a **bold**¦ b', ''], ['pla¦in', ''], ['¦', ''],
    ['¦**bold**¦', 'b'], ['a¦ **bold**¦', ''], ['**bo¦ld** a¦', ''],
  ]);
});

test('nested marks are all lit, from the outermost to the innermost', () => {
  all([
    ['**a *b¦c* d**', 'b i'], ['**a¦ *bc* d**', 'b'], ['***b¦i***', 'b i'], ['***¦bi¦***', 'b i'],
    ['||~~__*x¦y*__~~||', 'i u s spoiler'], ['**__¦a¦__ b**', 'b u'], ['*a **b¦** c*', 'b i'],
  ]);
});

test('adjacent marks are told apart', () => {
  all([
    ['**a¦** *b*', 'b'], ['**a** *b¦*', 'i'], ['**a**¦*b*', ''], ['**a¦**~~b~~', 'b'], ['**a**~~b¦~~', 's'],
    ['**a** m¦id **b**', ''], ['__a__||b¦||__c__', 'spoiler'], ['*a¦* *b*', 'i'], ['*a* ¦ *b*', ''],
    ['¦**a** **b**¦', ''],
  ]);
});

test('what the app draws as text is not a format', () => {
  all([
    ['snake_ca¦se_name', ''], ['2 * ¦3 * 4', ''], ['** no¦t bold **', ''], ['**un¦closed', ''], ['a ~on¦e~ b', ''],
  ]);
});

test('a pair with nothing in it yet is lit, so what is typed there is known', () => {
  all([['**¦**', 'b'], ['a *¦*', 'i'], ['***¦***', 'b i'], ['**~~¦~~**', 'b s'], ['||¦||', 'spoiler'], ['__¦__', 'u'], ['`¦`', ''], ['`¦`', 'code', true]]);
});

test('the Markdown group is read only where markdown is on', () => {
  all([
    ['# ti¦tle', 'heading', true], ['# ti¦tle', ''], ['> - a¦', 'quote list', true], ['- a¦\n> b', 'list', true],
    ['¦- a\n- b¦', 'list', true], ['¦- a\nb¦', '', true], ['#hash¦tag', '', true],
    ['a `co¦de` b', 'code', true], ['a `co¦de` b', ''], ['```\nx¦\n```', 'code', true], ['```\nx\n```\na¦', '', true],
    ['[la¦bel](http://a.b)', 'link', true], ['[label](ht¦tp://a.b)', 'link', true], ['[label](http://a.b)¦', '', true],
    ['**a *¦* b**', 'b i', true],
    ['`**a¦**`', 'code', true], ['**a `*` b¦**', 'b', true], ['```\n**a¦**\n```', 'code', true], ['**a\n\nb¦**', '', true],
  ]);
});

test('a format wraps the selection or the caret, which stays inside', () => {
  for (const [kind, mark] of [['b', '**'], ['i', '*'], ['u', '__'], ['s', '~~'], ['spoiler', '||']]) {
    assert.equal(press('a ¦word¦ b', kind), `a ${mark}¦word¦${mark} b`);
    assert.equal(press('a ¦', kind), `a ${mark}¦${mark}`);
  }
  assert.equal(press('**¦word¦**', 'i'), '***¦word¦***');
});

test('pressing a lit format takes its own marks away and no others', () => {
  assert.equal(press('a **bo¦ld** b', 'b'), 'a bo¦ld b');
  assert.equal(press('a ¦**bold**¦ b', 'b'), 'a ¦bold¦ b');
  assert.equal(press('***¦x¦***', 'i'), '**¦x¦**');
  assert.equal(press('***¦x¦***', 'b'), '*¦x¦*');
  assert.equal(press('**a *b¦c* d**', 'b'), 'a *b¦c* d');
  assert.equal(press('**a *b¦c* d**', 'i'), '**a b¦c d**');
  assert.equal(press('**a** **b¦**', 'b'), '**a** b¦');
  assert.equal(press('_i¦t_', 'i'), 'i¦t');
  assert.equal(press('a **¦**', 'b'), 'a ¦');
  assert.equal(press('||~~a¦~~||', 'spoiler'), '~~a¦~~');
});

test('pressing twice puts the text back', () => {
  for (const kind of ['b', 'i', 'u', 's', 'spoiler', 'heading', 'quote', 'list', 'code']) {
    for (const marked of ['say ¦two words¦ here', 'ca¦ret', '¦', 'one\n¦two\nthree¦', '¦ padded ¦']) {
      if (kind === 'code' && marked.includes('\n')) continue;
      assert.equal(press(press(marked, kind, true), kind, true), marked, `${kind}: ${marked}`);
    }
  }
});

test('Heading, Quote and List go at the start of each selected line', () => {
  assert.equal(press('one\ntw¦o', 'heading', true), 'one\n# tw¦o');
  assert.equal(press('o¦ne\n\ntw¦o\nthree', 'quote', true), '> o¦ne\n\n> tw¦o\nthree');
  assert.equal(press('¦one\ntwo\n¦three', 'list', true), '- ¦one\n- two\n¦three');
  assert.equal(press('¦- one\ntwo¦', 'list', true), '¦- one\n- two¦');
  assert.equal(press('> on¦e', 'list', true), '> - on¦e');
  assert.equal(press('> - on¦e', 'quote', true), '- on¦e');
  assert.equal(press('a¦', 'quote'), null);
});

test('Code is a span, or a block when it holds several lines', () => {
  assert.equal(press('a ¦b¦ c', 'code', true), 'a `¦b¦` c');
  assert.equal(press('¦a\nb¦', 'code', true), '```\n¦a\nb¦\n```');
  assert.equal(press('x ¦a\nb¦ y', 'code', true), 'x \n```\n¦a\nb¦\n```\n y');
  assert.equal(press('- ¦a\n- b¦', 'code', true), '```\n¦- a\n- b¦\n```');
  assert.equal(press('```\n¦a\nb¦\n```', 'code', true), '¦a\nb¦');
});

test('Link leaves the caret where the address goes', () => {
  assert.equal(press('see ¦this¦ now', 'link', true), 'see [this](¦) now');
  assert.equal(press('[la¦bel](http://a.b) x', 'link', true), 'la¦bel x');
  assert.equal(press('[label](htt¦p://a.b) x', 'link', true), 'label¦ x');
  assert.equal(press('¦this¦', 'link'), null);
});

test('a long run of marks is read in time', () => {
  const started = Date.now();
  format.active('*_|~'.repeat(500), 1000, 1000, true);
  format.active('*'.repeat(2000), 1000, 1000, false);
  assert.ok(Date.now() - started < 1500, `${Date.now() - started} ms`);
});
