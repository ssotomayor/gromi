(function () {
  // What each mark means, tried in the order features/markup_parse.rs tries them.
  const MARKS = [['**', 'b'], ['__', 'u'], ['||', 'spoiler'], ['~~', 's'], ['*', 'i'], ['_', 'i']];
  const WRAPS = { b: '**', i: '*', u: '__', s: '~~', spoiler: '||' };
  const LINES = {
    heading: { lead: /^(?:> ?)*(?:[-*+] )?/, has: /^#{1,6} /, add: '# ' },
    quote: { lead: /^/, has: /^> ?/, add: '> ' },
    list: { lead: /^(?:> ?)*/, has: /^[-*+] /, add: '- ' },
  };
  const space = ch => ch === undefined || ch === '' || /\s/u.test(ch);
  const word = ch => !!ch && /[\p{L}\p{N}]/u.test(ch);
  const before = (text, at) => Array.from(text.slice(Math.max(0, at - 2), at)).pop();
  const runLeft = (text, at, ch) => { let n = 0; while (text[at - n - 1] === ch) n += 1; return n; };
  const runRight = (text, at, ch) => { let n = 0; while (text[at + n] === ch) n += 1; return n; };

  // A span is {kind, from, open, close, to}: its marks are text[from, open) and text[close, to).
  const codeSpans = (text) => {
    const out = [];
    let at = 0, fence = null;
    for (const line of text.split('\n')) {
      const ticks = /^ {0,3}(`{3,})([^`]*)$/.exec(line);
      if (fence && ticks && ticks[1].length >= fence.size && !ticks[2].trim()) {
        out.push({ kind: 'code', from: fence.from, open: fence.open, close: Math.max(fence.open, at - 1), to: at + line.length });
        fence = null;
      } else if (!fence && ticks) {
        fence = { from: at, open: Math.min(text.length, at + line.length + 1), size: ticks[1].length };
      }
      at += line.length + 1;
    }
    if (fence) out.push({ kind: 'code', from: fence.from, open: fence.open, close: text.length, to: text.length });
    const fences = out.slice();
    for (let i = 0; i < text.length;) {
      const fenced = fences.find(f => i >= f.from && i < f.to);
      if (fenced) { i = fenced.to; continue; }
      if (text[i] !== '`') { i += 1; continue; }
      const size = runRight(text, i, '`');
      let close = -1;
      for (let j = i + size; j < text.length;) {
        if (fences.some(f => f.from === j) || text.startsWith('\n\n', j)) break;
        if (text[j] !== '`') { j += 1; continue; }
        const run = runRight(text, j, '`');
        if (run === size) { close = j; break; }
        j += run;
      }
      if (close < 0) { i += size; continue; }
      out.push({ kind: 'code', from: i, open: i + size, close, to: close + size });
      i = close + size;
    }
    return out;
  };

  const linkSpans = (text, code) => {
    const out = [];
    for (const m of text.matchAll(/\[([^\[\]\n]*)\]\(([^()\s]*)\)/g)) {
      if (code.some(c => m.index >= c.from && m.index < c.to)) continue;
      out.push({ kind: 'link', from: m.index, open: m.index + 1, close: m.index + 1 + m[1].length, to: m.index + m[0].length });
    }
    return out;
  };

  // `inline` of markup_parse.rs, right to left, with code and paragraph ends in the way where markdown is on.
  const markSpans = (text, code, markdown) => {
    const spans = new Array(text.length + 1).fill(null);
    const codeAt = i => code.find(c => i >= c.from && i < c.to);
    const closes = (j, mark) => !space(before(text, j - runLeft(text, j, mark[0])))
      && !(mark[0] === '_' && word(text[j + mark.length]));
    const closing = (from, mark) => {
      let content = false;
      for (let j = from; j < text.length;) {
        const inert = codeAt(j);
        if (inert) { j = inert.to; content = true; continue; }
        if (markdown && text.startsWith('\n\n', j)) return -1;
        if (content && text.startsWith(mark, j) && closes(j, mark)) return j;
        if (spans[j]) { j = spans[j].to; content = true; continue; }
        content = content || !'*_|~'.includes(text[j]);
        j += 1;
      }
      return -1;
    };
    for (let i = text.length - 1; i >= 0; i -= 1) {
      if (codeAt(i)) continue;
      for (const [mark, kind] of MARKS) {
        if (!text.startsWith(mark, i)) continue;
        if (mark[0] === '_' && word(before(text, i))) continue;
        if (space(text[i + runRight(text, i, mark[0])])) continue;
        const close = closing(i + mark.length, mark);
        if (close < 0) continue;
        spans[i] = { kind, from: i, open: i + mark.length, close, to: close + mark.length };
        break;
      }
    }
    // Only what is reached from the left is drawn: a mark inside another's mark is not one.
    const out = [];
    const walk = (from, to) => {
      for (let i = from; i < to;) {
        const span = spans[i];
        if (!span || span.to > to) { i += 1; continue; }
        out.push(span);
        walk(span.open, span.close);
        i = span.to;
      }
    };
    walk(0, text.length);
    return out;
  };

  // Marks hugging the caret or selection that the parser reads as text: a pair with nothing in it yet.
  const pairs = (text, start, end, markdown) => {
    const out = [];
    let l = start, r = end;
    for (;;) {
      const ch = text[l - 1];
      if (!ch || ch !== text[r] || !'*_~|`'.includes(ch) || (ch === '`' && !markdown)) return out;
      const run = Math.min(runLeft(text, l, ch), runRight(text, r, ch));
      const steps = ch === '~' || ch === '|' ? (run >= 2 ? [2] : [])
        : ch === '`' ? [run] : run === 1 ? [1] : run === 2 ? [2] : [1, 2];
      if (!steps.length) return out;
      for (const size of steps) {
        const kind = ch === '`' ? 'code' : MARKS.find(([mark]) => mark === ch.repeat(size))[1];
        out.push({ kind, from: l - size, open: l, close: r, to: r + size });
        l -= size; r += size;
      }
    }
  };

  const surrounding = (text, start, end, markdown) => {
    const code = markdown ? codeSpans(text) : [];
    const all = [...code, ...(markdown ? linkSpans(text, code) : []), ...markSpans(text, code, markdown)];
    const inCode = code.some(c => c.open <= start && end <= c.close);
    const found = all.filter(s => {
      if (s.kind === 'link' && s.from < start && end < s.to) return true;
      if (s.open <= start && end <= s.close) return true;
      return start < end && s.from <= start && end <= s.to;
    });
    // Between two formats, as in `**a**|*b*`, the marks on each side are already theirs.
    const taken = (from, to) => all.some(s => (from < s.open && s.from < to) || (from < s.to && s.close < to));
    if (!inCode) {
      for (const p of pairs(text, start, end, markdown)) {
        if (!found.some(s => s.kind === p.kind) && !taken(p.from, p.open) && !taken(p.close, p.to)) found.push(p);
      }
    }
    return found;
  };

  const linesOf = (text, start, end) => {
    const out = [];
    let at = text.lastIndexOf('\n', start - 1) + 1;
    if (start === 0) at = 0;
    for (;;) {
      const stop = text.indexOf('\n', at);
      const to = stop < 0 ? text.length : stop;
      out.push({ at, line: text.slice(at, to) });
      if (stop < 0 || to >= end) break;
      at = to + 1;
      // A selection ending at the start of a line does not reach into it.
      if (at === end && start < end) break;
    }
    const written = out.filter(l => l.line.trim());
    return written.length ? written : out.slice(0, 1);
  };
  const prefix = (kind, { at, line }) => {
    const { lead, has } = LINES[kind];
    const from = lead.exec(line)[0].length;
    const mark = has.exec(line.slice(from));
    return { at: at + from, size: mark ? mark[0].length : 0 };
  };
  const inLines = (text, start, end, kind) => linesOf(text, start, end).every(l => prefix(kind, l).size > 0);

  const active = (text, start, end, markdown) => {
    const kinds = new Set(surrounding(text, start, end, markdown).map(s => s.kind));
    if (markdown && !kinds.has('code')) {
      for (const kind of Object.keys(LINES)) if (inLines(text, start, end, kind)) kinds.add(kind);
    }
    return ['b', 'i', 'u', 's', 'spoiler', 'heading', 'quote', 'code', 'link', 'list'].filter(k => kinds.has(k));
  };

  // Where an offset lands once `edits`, in order and not overlapping, are made.
  const moved = (edits, offset) => {
    let out = offset;
    for (const { at, remove, insert } of edits) {
      if (at > offset) break;
      out += insert.length - Math.min(remove, offset - at);
    }
    return out;
  };

  const toggle = (text, start, end, kind, markdown) => {
    if (!WRAPS[kind] && !(markdown && (LINES[kind] || kind === 'code' || kind === 'link'))) return null;
    if (LINES[kind]) {
      const off = inLines(text, start, end, kind);
      const edits = linesOf(text, start, end).map(l => prefix(kind, l))
        .filter(p => off || !p.size)
        .map(p => ({ at: p.at, remove: off ? p.size : 0, insert: off ? '' : LINES[kind].add }));
      return { edits, start: moved(edits, start), end: moved(edits, end) };
    }
    const span = surrounding(text, start, end, markdown).filter(s => s.kind === kind)
      .sort((a, b) => b.from - a.from)[0];
    if (span) {
      const edits = [
        { at: span.from, remove: span.open - span.from, insert: '' },
        { at: span.close, remove: span.to - span.close, insert: '' },
      ];
      return { edits, start: moved(edits, start), end: moved(edits, end) };
    }
    const wrap = (head, tail, from, to) => ({
      edits: [{ at: start, remove: 0, insert: head }, { at: end, remove: 0, insert: tail }], start: from, end: to,
    });
    if (kind === 'link') {
      const url = end + 3;
      return wrap('[', ']()', url, url);
    }
    if (kind === 'code' && text.slice(start, end).includes('\n')) {
      // A list or a quote is taken in with its first line's mark, or that is left behind alone.
      const line = text.lastIndexOf('\n', start - 1) + 1;
      if (start && /^(?:> ?)*(?:[-*+] |#{1,6} )?$/.test(text.slice(line, start))) start = line;
      const head = (start === 0 || text[start - 1] === '\n' ? '' : '\n') + '```\n';
      const tail = (text[end - 1] === '\n' ? '' : '\n') + '```' + (end === text.length || text[end] === '\n' ? '' : '\n');
      return wrap(head, tail, start + head.length, end + head.length);
    }
    const mark = WRAPS[kind] || '`';
    return wrap(mark, mark, start + mark.length, end + mark.length);
  };

  return { active, toggle };
})()
