// The page's call room (client/assets/web-voice.js) against a stand-in call library.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../client/assets/web-voice.js', import.meta.url), 'utf8');
const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(resolve => setImmediate(resolve)); };
const START = { muted: false, deafened: false, input: null, output: null, soundboard: 0.5, bitrate: 64000, gains: {} };

function page({ protocol = 'https:', refuse = () => false, microphone = async () => {} } = {}) {
  const posted = [];
  const rooms = [];
  const keys = [];
  const RoomEvent = Object.fromEntries(['TrackSubscribed', 'TrackUnsubscribed', 'ActiveSpeakersChanged', 'Reconnecting',
    'Reconnected', 'Disconnected', 'EncryptionError', 'MediaDevicesError', 'AudioPlaybackStatusChanged'].map(name => [name, name]));
  class Room {
    constructor(options) {
      Object.assign(this, { options, handlers: {}, remoteParticipants: new Map(), canPlaybackAudio: true, left: false, mic: null });
      this.localParticipant = {
        setMicrophoneEnabled: async (on, capture, publish) => {
          await microphone();
          this.mic = { track: {}, muted: false, publish, mute: async () => { this.mic.muted = true; }, unmute: async () => { this.mic.muted = false; } };
        },
        getTrackPublication: () => this.mic,
      };
      rooms.push(this);
    }
    on(event, handler) { this.handlers[event] = handler; }
    emit(event, ...args) { this.handlers[event]?.(...args); }
    async setE2EEEnabled(on) { this.encrypting = on; }
    async connect(url, token, options) {
      this.url = url;
      if (refuse(url)) throw new Error(`refused ${url}`);
      Object.assign(this, { token, ice: options.rtcConfig.iceServers });
    }
    async disconnect() { this.left = true; }
    async switchActiveDevice() {}
    async startAudio() {}
  }
  const window = {
    location: { protocol },
    LivekitClient: { Room, RoomEvent, Track: { Source: { Microphone: 'microphone' } }, ExternalE2EEKeyProvider: class {} },
    __dxfE2eeWorkerSrc: 'worker source',
    postMessage: message => posted.push(message),
  };
  const context = vm.createContext({
    window, navigator: {}, console, setTimeout, clearTimeout, URL, Promise, Object, Array, Map, String, Math, Error,
    Blob: class {}, Worker: class { postMessage(message) { keys.push(message.data.keyString); } terminate() {} },
    document: { body: { appendChild() {} } },
  });
  context.URL.createObjectURL = () => 'blob:worker';
  context.URL.revokeObjectURL = () => {};
  vm.runInContext(source, context);
  const answers = () => posted.filter(message => message.__dxf === 'voice-room');
  return { voice: window.dxVoice, posted, rooms, keys, answers };
}

function track(sid, volumes) {
  return { sid, kind: 'audio', setVolume: v => volumes.set(sid, v), attach: () => ({ style: {}, remove() {} }), detach() {} };
}

test('a page over TLS dials only the addresses it may open, in order', async () => {
  const p = page({ refuse: url => url === 'wss://sfu.example' });
  await p.voice.connect(['ws://203.0.113.9:7880', 'wss://sfu.example', 'wss://host.example/sfu'], 'token', 'aa', true, 1, [{ urls: ['turn:t'] }], START);
  assert.deepEqual(p.rooms.map(room => room.url), ['wss://sfu.example', 'wss://host.example/sfu']);
  assert.equal(JSON.stringify(p.answers()), JSON.stringify([{ __dxf: 'voice-room', generation: 1, status: 'connected', url: 'wss://host.example/sfu' }]));
  assert.equal(JSON.stringify(p.rooms[1].ice), JSON.stringify([{ urls: ['turn:t'] }]));
  assert.equal(p.rooms[0].left, true, 'the room that could not connect is closed');
});

test('a page over TLS with no address it may open says so instead of dialing', async () => {
  const p = page();
  await p.voice.connect(['ws://203.0.113.9:7880'], 'token', 'aa', true, 1, [], START);
  assert.equal(p.rooms.length, 0);
  assert.match(p.answers()[0].error, /wss:\/\//);
  const local = page();
  await local.voice.connect(['ws://127.0.0.1:7880'], 'token', 'aa', true, 1, [], START);
  assert.equal(local.answers()[0].status, 'connected', 'this machine is the exception');
});

test('no room is made before the key is in hand, and the worker has it before the room connects', async () => {
  const p = page();
  const joining = p.voice.connect(['wss://host.example/sfu'], 'token', null, true, 1, [], START);
  await settle();
  assert.equal(p.rooms.length, 0);
  p.voice.setKey('c0ffee');
  await joining;
  assert.deepEqual(p.keys, ['c0ffee']);
  assert.equal(p.rooms[0].encrypting, true);
  assert.ok(p.rooms[0].options.e2ee.worker);
  assert.equal(p.answers()[0].status, 'connected');
});

test('a newer join replaces an older one, which answers nothing', async () => {
  const p = page();
  const first = p.voice.connect(['wss://one.example'], 'token', null, true, 1, [], START);
  await settle();
  const second = p.voice.connect(['wss://two.example'], 'token', 'aa', true, 2, [], START);
  await Promise.all([first, second]);
  assert.deepEqual(p.answers().map(answer => answer.generation), [2]);
  assert.deepEqual(p.rooms.map(room => room.url), ['wss://two.example']);
});

test('a refused microphone leaves a listener in the call', async () => {
  const p = page({ microphone: async () => { throw new Error('Permission denied'); } });
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 1, [], START);
  assert.equal(p.answers()[0].status, 'connected');
  assert.equal(p.posted.find(message => message.__dxf === 'voice-mic').error, 'Permission denied');
  assert.equal(p.rooms[0].left, false);
});

test('the microphone is published muted when the call starts muted, and follows the button', async () => {
  const p = page();
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 1, [], { ...START, muted: true });
  const { mic } = p.rooms[0];
  assert.equal(mic.muted, true);
  assert.equal(mic.publish.dtx, true);
  assert.equal(mic.publish.audioPreset.maxBitrate, 64000);
  await p.voice.setMuted(false);
  assert.equal(mic.muted, false);
  await p.voice.setDeafened(true);
  assert.equal(mic.muted, true, 'deafened is also not heard');
});

test('each track plays at its person\'s volume, a sound at the soundboard\'s, and nothing while deafened', async () => {
  const p = page();
  const volumes = new Map();
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 1, [], { ...START, gains: { alice: 0.25 } });
  const room = p.rooms[0];
  room.emit('TrackSubscribed', track('a', volumes), { trackName: 'mic' }, { identity: 'alice' });
  room.emit('TrackSubscribed', track('b', volumes), { trackName: 'mic' }, { identity: 'bob' });
  room.emit('TrackSubscribed', track('s', volumes), { trackName: 'soundboard' }, { identity: 'alice' });
  assert.deepEqual([...volumes], [['a', 0.25], ['b', 1], ['s', 0.5]]);
  p.voice.setUserVolume('bob', 2);
  assert.equal(volumes.get('b'), 1, 'an element plays no louder than 1');
  p.voice.setUserVolume('bob', 0);
  await p.voice.setDeafened(true);
  assert.deepEqual([...volumes.values()], [0, 0, 0]);
  await p.voice.setDeafened(false);
  assert.deepEqual([...volumes], [['a', 0.25], ['b', 0], ['s', 0.5]]);
});

test('speaking is the room\'s word on this participant, and never while muted', async () => {
  const p = page();
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 1, [], START);
  const room = p.rooms[0];
  const spoken = () => p.posted.filter(message => message.__dxf === 'voice-speaking').map(message => message.speaking);
  room.emit('ActiveSpeakersChanged', [room.localParticipant]);
  room.emit('ActiveSpeakersChanged', [room.localParticipant]);
  room.emit('ActiveSpeakersChanged', []);
  assert.deepEqual(spoken(), [true, false]);
  await p.voice.setMuted(true);
  room.emit('ActiveSpeakersChanged', [room.localParticipant]);
  assert.deepEqual(spoken(), [true, false]);
});

test('a room that ends by itself is reported lost; one we left is not', async () => {
  const p = page();
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 1, [], START);
  p.rooms[0].emit('Disconnected', 'SERVER_SHUTDOWN');
  assert.equal(p.answers().at(-1).status, 'lost');
  await p.voice.connect(['wss://host.example/sfu'], 'token', 'aa', true, 2, [], START);
  await p.voice.disconnect();
  p.rooms[1].emit('Disconnected', 'CLIENT_INITIATED');
  assert.equal(p.answers().at(-1).status, 'connected');
  assert.equal(p.rooms[1].left, true);
});
