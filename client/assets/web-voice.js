// A page's call: the `voice-{channel}` room the native app joins in Rust (#731).
// One room, the microphone published into it, every other audio track played.
(function () {
  if (window.dxVoice) return;
  const LK = () => window.LivekitClient || window.LiveKitClient;
  const SOUNDBOARD = 'soundboard';

  let room = null;
  let request = null;
  let worker = null, workerUrl = null, provider = null;
  let key = null, keyWaiters = [];
  let muted = false, deafened = false;
  let inputLabel = null, outputLabel = null;
  let soundboardGain = 1;
  let speaking = false;
  const gains = new Map();
  const playing = new Map();

  function post(kind, extra) {
    try { window.postMessage(Object.assign({ __dxf: kind }, extra || {}), '*'); } catch (e) {}
  }
  function text(e) { return String((e && e.message) || e); }
  function person(identity) {
    const at = identity.indexOf('#');
    return at < 0 ? identity : identity.slice(0, at);
  }

  // A page served over TLS may not open ws:// anywhere but this machine.
  function reachable(url) {
    try {
      const u = new URL(url);
      if (u.protocol === 'wss:') return true;
      if (u.protocol !== 'ws:') return false;
      return window.location.protocol !== 'https:' || ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname);
    } catch (e) { return false; }
  }

  function dropWorker() {
    if (worker) { try { worker.terminate(); } catch (e) {} }
    if (workerUrl) { try { URL.revokeObjectURL(workerUrl); } catch (e) {} }
    worker = null; workerUrl = null; provider = null;
  }
  // As text, never a CryptoKey: see assets/e2ee-worker-shim.js (trap 16).
  function postKey() {
    if (!worker || !key) return;
    worker.postMessage({ kind: 'setKeyRaw', data: { keyString: key, keyIndex: 0, updateCurrentKeyIndex: true } });
  }
  function hold(next) {
    key = next || null;
    if (!key) return;
    const waiting = keyWaiters; keyWaiters = [];
    waiting.forEach(function (resolve) { resolve(); });
  }
  function setKey(next) {
    hold(next);
    if (!key || !provider) return;
    try {
      postKey();
      if (room) Promise.resolve(room.setE2EEEnabled(true)).catch(function (e) { post('voice-problem', { detail: 'rekey: ' + text(e) }); });
    } catch (e) { post('voice-problem', { detail: 'rekey: ' + text(e) }); }
  }
  function awaitKey(ms) {
    if (key) return Promise.resolve(true);
    return new Promise(function (resolve) {
      let timer = null;
      const done = function () { clearTimeout(timer); resolve(!!key); };
      keyWaiters.push(done);
      timer = setTimeout(done, ms);
    });
  }

  function volumeOf(entry) {
    if (deafened) return 0;
    const gain = entry.sound ? soundboardGain : (gains.has(entry.person) ? gains.get(entry.person) : 1);
    // An element plays no louder than 1; a boost above it needs a gain node this room does not have.
    return Math.max(0, Math.min(1, gain));
  }
  function applyVolumes() {
    playing.forEach(function (entry) { try { entry.track.setVolume(volumeOf(entry)); } catch (e) {} });
  }
  function applySink() {
    const devices = navigator.mediaDevices;
    const wanted = outputLabel;
    if (!room || !devices || !devices.enumerateDevices) return;
    const lookup = wanted
      ? devices.enumerateDevices().then(function (all) {
        const found = all.find(function (d) { return d.kind === 'audiooutput' && d.label === wanted; });
        return found ? found.deviceId : null;
      })
      : Promise.resolve('default');
    const current = room;
    lookup.then(function (id) {
      if (id === null || room !== current || outputLabel !== wanted) return;
      return current.switchActiveDevice('audiooutput', id);
    }).catch(function (e) { console.warn('[dxVoice] output change failed', e); });
  }
  function play(track, pub, participant) {
    if (!track || track.kind !== 'audio' || playing.has(track.sid)) return;
    const entry = { track: track, person: person(participant.identity), sound: pub.trackName === SOUNDBOARD, el: null };
    try {
      track.setVolume(volumeOf(entry));
      entry.el = track.attach();
      entry.el.style.display = 'none';
      document.body.appendChild(entry.el);
    } catch (e) { console.warn('[dxVoice] could not play a track', e); return; }
    playing.set(track.sid, entry);
  }
  function stop(track) {
    const entry = track && playing.get(track.sid);
    if (!entry) return;
    try { entry.track.detach(entry.el); } catch (e) {}
    if (entry.el) entry.el.remove();
    playing.delete(track.sid);
  }
  function stopAll() {
    Array.from(playing.values()).forEach(function (entry) { stop(entry.track); });
  }
  function said(next) {
    next = !!next && !muted;
    if (next === speaking) return;
    speaking = next;
    post('voice-speaking', { speaking: speaking });
  }

  async function micDevice() {
    const devices = navigator.mediaDevices;
    if (!inputLabel || !devices || !devices.enumerateDevices) return undefined;
    const all = await devices.enumerateDevices();
    const found = all.find(function (d) { return d.kind === 'audioinput' && d.label === inputLabel; });
    return found ? found.deviceId : undefined;
  }
  async function openMic(current, bitrate) {
    const deviceId = await micDevice();
    if (room !== current) return;
    const capture = { echoCancellation: true, noiseSuppression: true, autoGainControl: true };
    if (deviceId) capture.deviceId = deviceId;
    await current.localParticipant.setMicrophoneEnabled(true, capture, { dtx: true, red: false, audioPreset: { maxBitrate: bitrate } });
    if (room !== current) return;
    await applyMute();
  }
  // Muted, not unpublished: the device stays open and the track keeps its place in the room.
  async function applyMute() {
    if (!room) return;
    const pub = room.localParticipant.getTrackPublication(LK().Track.Source.Microphone);
    if (!pub || !pub.track) return;
    if (muted || deafened) { await pub.mute(); said(false); } else { await pub.unmute(); }
  }

  async function leave(previous) {
    stopAll();
    said(false);
    if (previous) { try { await previous.disconnect(); } catch (e) {} }
  }

  async function join(lk, url, token, iceServers, encrypt, current) {
    dropWorker();
    const opts = { adaptiveStream: false, dynacast: false };
    // A room that cannot be encrypted is not joined: joining anyway would hand the SFU the call in the clear.
    if (encrypt) {
      if (!window.__dxfE2eeWorkerSrc) throw Object.assign(new Error('the encryption worker was not loaded'), { final: true });
      provider = new lk.ExternalE2EEKeyProvider();
      workerUrl = URL.createObjectURL(new Blob([window.__dxfE2eeWorkerSrc], { type: 'application/javascript' }));
      worker = new Worker(workerUrl);
      opts.e2ee = { keyProvider: provider, worker: worker };
    }
    const next = new lk.Room(opts);
    if (encrypt) {
      postKey();
      await next.setE2EEEnabled(true);
    }
    const mine = () => room === next;
    next.on(lk.RoomEvent.TrackSubscribed, function (track, pub, participant) { if (mine()) { play(track, pub, participant); applySink(); } });
    next.on(lk.RoomEvent.TrackUnsubscribed, function (track) { stop(track); });
    next.on(lk.RoomEvent.ActiveSpeakersChanged, function (speakers) {
      if (mine()) said(speakers.some(function (p) { return p === next.localParticipant; }));
    });
    next.on(lk.RoomEvent.Reconnecting, function () { if (mine()) post('voice-room', { generation: current.generation, status: 'reconnecting' }); });
    next.on(lk.RoomEvent.Reconnected, function () { if (mine()) post('voice-room', { generation: current.generation, status: 'reconnected' }); });
    next.on(lk.RoomEvent.Disconnected, function (reason) {
      if (!mine()) return;
      room = null;
      stopAll(); said(false); dropWorker();
      post('voice-room', { generation: current.generation, status: 'lost', error: 'The call was disconnected (' + String(reason) + ').' });
    });
    next.on(lk.RoomEvent.EncryptionError, function (e) { if (mine()) post('voice-problem', { detail: 'undecryptable: ' + text(e) }); });
    next.on(lk.RoomEvent.MediaDevicesError, function (e) { if (mine()) post('voice-mic', { error: text(e) }); });
    next.on(lk.RoomEvent.AudioPlaybackStatusChanged, function () {
      if (mine()) post('voice-playback', { blocked: next.canPlaybackAudio === false });
    });
    try {
      await next.connect(url, token, { autoSubscribe: true, rtcConfig: { iceServers: iceServers || [] } });
    } catch (e) {
      try { await next.disconnect(); } catch (ignored) {}
      throw e;
    }
    return next;
  }

  async function connect(urls, token, startKey, encrypt, generation, iceServers, start) {
    const current = { generation: generation };
    request = current;
    const live = () => request === current;
    const fail = function (error) { if (live()) post('voice-room', { generation: generation, status: 'failed', error: error }); };
    hold(startKey);
    muted = !!start.muted; deafened = !!start.deafened;
    inputLabel = start.input || null; outputLabel = start.output || null;
    soundboardGain = start.soundboard;
    gains.clear();
    Object.keys(start.gains || {}).forEach(function (k) { gains.set(k, start.gains[k]); });
    const previous = room;
    room = null;
    await leave(previous);
    if (!live()) return;
    for (let i = 0; i < 100 && !LK() && live(); i++) await new Promise(function (r) { setTimeout(r, 50); });
    if (!live()) return;
    const lk = LK();
    if (!lk) return fail('The call library did not load.');
    if (encrypt && !(await awaitKey(10000))) {
      return fail('The voice encryption key did not arrive. Leave and rejoin the channel.');
    }
    if (!live()) return;
    const open = urls.filter(reachable);
    if (!open.length) {
      return fail('This server\'s voice address cannot be opened from a web page. It needs wss://.');
    }
    let joined = null, used = null, last = null;
    for (const url of open) {
      try {
        joined = await join(lk, url, token, iceServers, encrypt, current);
        used = url;
        break;
      } catch (e) {
        last = text(e);
        dropWorker();
        if (!live()) return;
        if (e && e.final) break;
      }
    }
    if (!joined) return fail(last || 'Could not reach the voice server.');
    if (!live()) { dropWorker(); try { await joined.disconnect(); } catch (e) {} return; }
    room = joined;
    joined.remoteParticipants.forEach(function (participant) {
      participant.trackPublications.forEach(function (pub) { if (pub.track) play(pub.track, pub, participant); });
    });
    applySink();
    if (joined.canPlaybackAudio === false) post('voice-playback', { blocked: true });
    post('voice-room', { generation: generation, status: 'connected', url: used });
    // After the answer: a refused microphone leaves a listener in the call, not a failed join.
    try { await openMic(joined, start.bitrate); } catch (e) { if (room === joined) post('voice-mic', { error: text(e) }); }
  }

  async function disconnect() {
    request = null;
    const previous = room;
    room = null;
    await leave(previous);
    dropWorker();
  }

  async function listDevices() {
    const devices = navigator.mediaDevices;
    if (!devices || !devices.enumerateDevices) return post('voice-devices', { inputs: [], outputs: [] });
    try {
      const all = await devices.enumerateDevices();
      // Before the microphone is granted every label is empty; an empty name is not a choice.
      const named = function (kind) {
        return all.filter(function (d) { return d.kind === kind && d.label; }).map(function (d) { return d.label; });
      };
      post('voice-devices', { inputs: named('audioinput'), outputs: named('audiooutput') });
    } catch (e) { post('voice-devices', { inputs: [], outputs: [] }); }
  }

  async function setDevices(input, output) {
    const changedInput = (input || null) !== inputLabel;
    inputLabel = input || null; outputLabel = output || null;
    applySink();
    if (!room || !changedInput) return;
    const current = room;
    try {
      const id = await micDevice();
      if (room === current) await current.switchActiveDevice('audioinput', id || 'default');
    } catch (e) { post('voice-mic', { error: text(e) }); }
  }

  window.dxVoice = {
    connect: function () { return connect.apply(null, arguments).catch(function (e) {
      post('voice-room', { generation: arguments[4], status: 'failed', error: text(e) });
    }); },
    disconnect: disconnect,
    setKey: setKey,
    setMuted: function (next) { muted = !!next; return applyMute().catch(function (e) { post('voice-mic', { error: text(e) }); }); },
    setDeafened: function (next) {
      deafened = !!next; applyVolumes();
      return applyMute().catch(function (e) { post('voice-mic', { error: text(e) }); });
    },
    setUserVolume: function (who, gain) { gains.set(who, gain); applyVolumes(); },
    setSoundboardVolume: function (gain) { soundboardGain = gain; applyVolumes(); },
    setDevices: setDevices,
    listDevices: listDevices,
    // A browser plays nothing until the person has touched the page; this is that touch's handler.
    resume: function () { return room ? room.startAudio().catch(function () {}) : Promise.resolve(); },
  };
})();
