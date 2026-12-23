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
