function (id, key) {
  const grid = document.getElementById(id);
  const tiles = grid ? Array.from(grid.querySelectorAll('[role="option"]')) : [];
  if (!tiles.length) return;
  const at = tiles.findIndex(tile => tile.parentElement.contains(document.activeElement));
  if (at < 0) {
    (tiles.find(tile => tile.tabIndex === 0) || tiles[0]).focus();
    return;
  }
  const top = tile => Math.round(tile.getBoundingClientRect().top);
  const second = tiles.findIndex(tile => top(tile) > top(tiles[0]));
  const columns = second < 0 ? tiles.length : second;
  const last = tiles.length - 1;
  if (key === 'ArrowUp' && at < columns) {
    const search = grid.closest('[role="dialog"]')?.querySelector('input');
    if (search) search.focus();
    return;
  }
  let next = { ArrowLeft: at - 1, ArrowRight: at + 1, ArrowUp: at - columns, ArrowDown: at + columns, Home: 0, End: last }[key];
  // Down from a full row over a short one lands on its last tile; from the last row it stays.
  if (key === 'ArrowDown' && next > last) next = Math.floor(at / columns) < Math.floor(last / columns) ? last : at;
  tiles[Math.max(0, Math.min(last, next))].focus();
}
