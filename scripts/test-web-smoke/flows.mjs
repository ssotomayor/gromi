// One export per visit. `page.env` carries what the run passes between visits.
const PASSPHRASE = 'correct horse battery';

async function signIn(page, name) {
  if (page.text().includes('Unlock Gromi')) {
    await page.type('input[name=passphrase]', PASSPHRASE);
    await page.submit();
  } else {
    await page.until('Choose a passphrase');
    await page.type('input[name=passphrase]', PASSPHRASE);
    await page.type('input[name=passphrase-again]', PASSPHRASE);
    await page.submit();
    await page.until('Set up your identity');
    await page.click('Create new identity');
    await page.until('Recovery phrase');
    await page.type('input[type=text]', name);
    await page.click("I've saved my phrase");
  }
  await page.until('Identity ready');
}

export async function firstVisit(page) {
  await page.until('Choose a passphrase');
  await page.type('input[name=passphrase]', 'short');
  await page.type('input[name=passphrase-again]', 'short');
  await page.submit();
  await page.until('Use at least 8 characters.');
  await page.type('input[name=passphrase]', PASSPHRASE);
  await page.type('input[name=passphrase-again]', 'another horse battery');
  await page.submit();
  await page.until('The two passphrases do not match.');
  await signIn(page, 'smoke');
  await page.sleep(3000);
  const keys = page.storageKeys();
  page.expect(keys.some(k => /\/identities\/[0-9a-f]{64}\.json$/.test(k)), `no key file in ${keys}`);
  page.expect(keys.includes('gromi-file:/gromi/identity.json'), `no pointer in ${keys}`);
  for (const key of keys) {
    const value = page.window.localStorage.getItem(key);
    page.expect(!/nsec1|"seed_phrase"/.test(value) && !value.includes(PASSPHRASE), `${key} holds a secret in the clear`);
  }
}

export async function returnVisit(page) {
  await page.until('Unlock Gromi');
  await page.type('input[name=passphrase]', 'wrong horse battery');
  await page.submit();
  await page.until('That passphrase does not open the keys in this browser.');
  await page.type('input[name=passphrase]', PASSPHRASE);
  await page.submit();
  await page.until('Identity ready · smoke');
}

export async function forgotten(page) {
  await page.until('Unlock Gromi');
  await page.click('Forgot your passphrase?');
  await page.click("Erase this browser's keys");
  await page.until('Choose a passphrase');
  page.expect(page.storageKeys().length === 0, `erased, but kept ${page.storageKeys()}`);
}

export async function server(page) {
  await signIn(page, 'smoke');
  const box = [...page.window.document.querySelectorAll('input')].find(i => /server name/.test(i.placeholder || ''));
  page.expect(box, 'no address box on Home');
  await page.type(box, page.env.SMOKE_SERVER);
  await page.press(box, 'Enter');
  await page.until('Connected');
  await page.until('#general');
  const said = `hello from a page ${Date.now()}`;
  await page.compose(said);
  await page.until(() => page.text().includes(said) && !page.find('Message #general')?.textContent.includes(said));
  await page.click('Messages');
  await page.until('Direct Messages');
  await page.click('Edit your profile');
  await page.until('How you look on every server and in DMs');
}

async function join(page) {
  const box = [...page.window.document.querySelectorAll('input')].find(i => /server name/.test(i.placeholder || ''));
  await page.type(box, page.env.SMOKE_SERVER);
  await page.press(box, 'Enter');
  await page.until('Connected');
  await page.until('#general');
}

export async function pictureOwner(page) {
  await signIn(page, 'painter');
}

const drawn = page => page.window.document.querySelectorAll('.dxf-avatar img[src^="data:image/png"]').length;

// The saved picture reaches the server, and a page draws what the server holds.
export async function pictureShown(page) {
  await signIn(page, 'painter');
  await page.sleep(6000);
  await join(page);
  await page.until(() => drawn(page) > 0);
  await page.sleep(3000);
  page.expect(drawn(page) > 0, 'the picture went away after joining');
}

// A stranger's DM lands in Requests, which is what the count proves arrived.
export async function dmListen(page) {
  await signIn(page, 'bob');
  await page.sleep(5000);
}

export async function dmWrite(page) {
  await signIn(page, 'alice');
  await page.click('Messages');
  const box = [...page.window.document.querySelectorAll('input')].find(i => /npub/.test(i.placeholder || ''));
  page.expect(box, 'no npub box');
  await page.type(box, page.env.SMOKE_PEER);
  await page.press(box, 'Enter');
  await page.until('@bob');
  await page.compose('hello over a relay');
  await page.until('You: hello over a relay');
  await page.sleep(3000);
}

export async function dmRead(page) {
  await signIn(page, 'bob');
  await page.click('Messages');
  await page.until('Requests 1');
}

// jsdom has no WebRTC, so the call library is a stand-in that records what the page
// asks of it. This proves the join, the key, mute and leave reach the room, not that it carries sound.
function fakeCallLibrary(page) {
  const { window } = page;
  const calls = [];
  page.calls = calls;
  const RoomEvent = Object.fromEntries(['TrackSubscribed', 'TrackUnsubscribed', 'ActiveSpeakersChanged', 'Reconnecting',
    'Reconnected', 'Disconnected', 'EncryptionError', 'MediaDevicesError', 'AudioPlaybackStatusChanged'].map(name => [name, name]));
  class Room {
    constructor(options) {
      this.handlers = {};
      this.remoteParticipants = new Map();
      this.canPlaybackAudio = true;
      const mic = { track: {}, mute: async () => calls.push(['mic', 'muted']), unmute: async () => calls.push(['mic', 'open']) };
      this.localParticipant = {
        setMicrophoneEnabled: async (on, capture, publish) => { calls.push(['microphone', on, publish]); this.mic = mic; },
        getTrackPublication: () => this.mic,
      };
      calls.push(['room', { encrypted: !!options.e2ee }]);
    }
    on(event, handler) { this.handlers[event] = handler; }
    async setE2EEEnabled(on) { calls.push(['encryption', on]); }
    async connect(url, token, options) {
      calls.push(['connect', url, token, options]);
      if (!url.endsWith('/sfu')) throw new Error('could not establish signal connection');
    }
    async disconnect() { calls.push(['disconnect']); }
    async switchActiveDevice() {}
    async startAudio() {}
  }
  window.LivekitClient = { Room, RoomEvent, Track: { Source: { Microphone: 'microphone' } }, ExternalE2EEKeyProvider: class {} };
  window.__dxfE2eeWorkerSrc = 'stand-in';
  window.Worker = class { postMessage(message) { calls.push(['worker', message]); } terminate() {} };
  window.URL.createObjectURL = () => 'blob:stand-in';
  window.URL.revokeObjectURL = () => {};
}

export const setup = { voice: fakeCallLibrary };

export async function voice(page) {
  const { calls } = page;
  const named = name => calls.filter(call => call[0] === name);
  await signIn(page, 'smoke');
  const box = [...page.window.document.querySelectorAll('input')].find(i => /server name/.test(i.placeholder || ''));
  await page.type(box, page.env.SMOKE_SERVER);
  await page.press(box, 'Enter');
  await page.until('#general');
  await page.click('General Voice');
  await page.until(() => named('microphone').length > 0);

  const dialed = named('connect');
  page.expect(dialed.length === 2 && dialed[1][1].endsWith('/sfu'), `the gateway's /sfu door is tried after the direct address: ${dialed.map(c => c[1])}`);
  page.expect(/^ey[\w-]+\.[\w-]+\.[\w-]+$/.test(dialed[1][2]), 'the room is given a token');
  page.expect(named('room').every(call => call[1].encrypted), 'every room is made encrypted');
  const keyed = named('worker').filter(call => call[1].kind === 'setKeyRaw');
  page.expect(keyed.length > 0 && /^[0-9a-f]{64}$/.test(keyed.at(-1)[1].data.keyString), 'the worker is given the call key as text');
  page.expect(calls.findIndex(c => c[0] === 'worker') < calls.findIndex(c => c[0] === 'connect'), 'the key is in the worker before the room connects');
  page.expect(named('microphone')[0][2].dtx === true, 'the microphone is published with DTX');
  await page.until(() => !!page.find('voice connected'));

  await page.click('Mute mic');
  await page.until(() => calls.some(call => call[0] === 'mic' && call[1] === 'muted'));
  await page.click('Unmute mic');
  await page.until(() => calls.at(-1)[0] === 'mic' && calls.at(-1)[1] === 'open');

  const before = named('disconnect').length;
  await page.click('Leave voice');
  await page.until(() => named('disconnect').length > before);
  await page.until(() => !page.find('voice connected'));
}
