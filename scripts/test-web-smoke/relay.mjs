// A NIP-01 relay for the smoke run: keeps what it is sent, answers REQ, checks no signature.
import { WebSocketServer } from 'ws';

const replaceable = kind => kind === 0 || kind === 3 || (kind >= 10000 && kind < 20000);
const addressable = kind => kind >= 30000 && kind < 40000;
const dTag = event => (event.tags.find(tag => tag[0] === 'd') || [])[1] || '';

function matches(filter, event) {
  if (filter.ids && !filter.ids.includes(event.id)) return false;
  if (filter.authors && !filter.authors.includes(event.pubkey)) return false;
  if (filter.kinds && !filter.kinds.includes(event.kind)) return false;
  if (filter.since && event.created_at < filter.since) return false;
  if (filter.until && event.created_at > filter.until) return false;
  return Object.entries(filter).every(([key, wanted]) =>
    key[0] !== '#' || event.tags.some(tag => tag[0] === key.slice(1) && wanted.includes(tag[1])));
}

export function startRelay(port) {
  const events = new Map();
  const subscriptions = new Map();
  const server = new WebSocketServer({ host: '127.0.0.1', port });
  server.on('connection', socket => {
    subscriptions.set(socket, new Map());
    socket.on('close', () => subscriptions.delete(socket));
    socket.on('message', raw => {
      let frame;
      try { frame = JSON.parse(raw.toString()); } catch { return; }
      if (frame[0] === 'EVENT') {
        const event = frame[1];
        const slot = replaceable(event.kind) ? `${event.kind}:${event.pubkey}`
          : addressable(event.kind) ? `${event.kind}:${event.pubkey}:${dTag(event)}` : event.id;
        const held = events.get(slot);
        const duplicate = held?.id === event.id;
        const fresh = !held || (!duplicate && held.created_at <= event.created_at);
        if (fresh) events.set(slot, event);
        socket.send(JSON.stringify(['OK', event.id, true, duplicate ? 'duplicate: have it' : '']));
        if (!fresh) return;
        for (const [peer, wanted] of subscriptions) {
          for (const [id, filters] of wanted) {
            if (filters.some(filter => matches(filter, event))) peer.send(JSON.stringify(['EVENT', id, event]));
          }
        }
      } else if (frame[0] === 'REQ') {
        const [, id, ...filters] = frame;
        subscriptions.get(socket)?.set(id, filters);
        const sent = new Set();
        for (const filter of filters) {
          const found = [...events.values()].filter(event => matches(filter, event))
            .sort((a, b) => b.created_at - a.created_at).slice(0, filter.limit || 500);
          for (const event of found) {
            if (sent.has(event.id)) continue;
            sent.add(event.id);
            socket.send(JSON.stringify(['EVENT', id, event]));
          }
        }
        socket.send(JSON.stringify(['EOSE', id]));
      } else if (frame[0] === 'CLOSE') {
        subscriptions.get(socket)?.delete(frame[1]);
      }
    });
  });
  return { held: () => [...events.values()], close: () => server.close() };
}
