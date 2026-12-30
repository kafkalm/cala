// Exercise the exact Xcode resource in headless DOM tests. Only the WKWebView
// host is substituted. Pairing, permissions and all operations hit the test Core.
// Native palette, gestures and cache persistence are covered by CalaUITests.
const path = require('node:path');
const resource = path.resolve(__dirname, '../../ios/Resources/index.html');

exports.openIOS = async function openIOS(page, origin, pairURL) {
  const url = origin + '/index.html';
  await page.route(url, (route) => route.fulfill({ path: resource, contentType: 'text/html' }));
  if (pairURL) {
    // In the app the native bridge resolves a short code before claiming it
    // on the execution host. The registry here is a private test instance.
    await page.exposeFunction('resolveTestCode', async code => {
      const result = await fetch(pairURL + '/v1/pair/resolve', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ code }),
      });
      if (!result.ok) throw Error('Invalid or expired pairing invite');
      return (await result.json()).qr_payload;
    });
  }
  await page.addInitScript(() => {
    if (window !== window.top) return; // WKUserScript is main-frame only.
    const key = 'ios.test.pair';
    const paired = () => JSON.parse(sessionStorage.getItem(key) || 'null');
    let direct;
    window.calaMobile = {
      paired: !!paired(),
      scope: paired()?.device_id || '',
      async call({ op, path, method, body, key: idempotencyKey, invitation, deviceName, id }) {
        if (op === 'focusInput') return document.getElementById(id).focus({ preventScroll: true });
        if (op === 'pastePairingLink') return navigator.clipboard.readText();
        if (op === 'pair') {
          const invite = invitation.startsWith('{') ? JSON.parse(invitation)
            : /^\d{8}$/.test(invitation) ? await window.resolveTestCode(invitation) : undefined;
          const reply = await fetch('/v1/pairing/claim', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ code: invite?.code || invitation, device_name: deviceName ?? 'iPhone' }),
          });
          const grant = await reply.json();
          if (!reply.ok) throw Error(grant.error);
          sessionStorage.setItem(key, JSON.stringify(grant));
          return { scope: grant.device_id };
        }
        if (op !== 'request') throw Error('Unsupported iOS host call ' + op);
        // This fixture has one direct Core. MobileHost strips its own prefix
        // and forwards requests for the other computers unchanged.
        const prefix = '/v1/workspace/v2/hosts/' + direct + '/';
        if (path.startsWith(prefix)) path = '/v1/' + path.slice(prefix.length);
        const response = await fetch(path, {
          method,
          cache: 'no-store',
          redirect: 'error',
          headers: {
            Authorization: 'Bearer ' + paired()?.token,
            ...(idempotencyKey && { 'Idempotency-Key': idempotencyKey }),
            ...(body !== undefined && { 'Content-Type': 'application/json' }),
          },
          body: JSON.stringify(body),
        });
        if (response.status === 401) sessionStorage.removeItem(key);
        let blob = await response.blob();
        if (response.ok && path === '/v1/workspace/v2') {
          const { host_id, name, personal, targets } = JSON.parse(await blob.text());
          direct = host_id;
          const local = { host_id, name, paired: true, available: true };
          blob = new Blob([JSON.stringify({
            phone: true, host_id: '', personal, default_host: direct, targets: [local, ...targets],
          })], { type: 'application/json' });
        }
        const reader = new FileReader();
        const data = await new Promise((resolve, reject) => {
          reader.onload = () => resolve(reader.result.split(',')[1]);
          reader.onerror = () => reject(reader.error);
          reader.readAsDataURL(blob);
        });
        return { status: response.status, mime: blob.type, data };
      },
    };
    // Correspond to the semantic UIColor names supplied by the native host.
    const palette = {
      background: ['#f2f2f7', '#000'],
      card: ['#fff', '#1c1c1e'],
      surface: ['#f2f2f7', '#2c2c2e'],
      label: ['#000', '#fff'],
      secondary: ['#3c3c4399', '#ebebf599'],
      tertiary: ['#3c3c434d', '#ebebf54d'],
      separator: ['#3c3c434a', '#54545899'],
      fill: ['#7676801f', '#7676803d'],
      blue: ['#007aff', '#0a84ff'],
      orange: ['#ff9500', '#ff9f0a'],
      green: ['#34c759', '#30d158'],
      red: ['#ff3b30', '#ff453a'],
    };
    document.addEventListener(
      'DOMContentLoaded',
      () => {
        for (const [name, colors] of Object.entries(palette)) {
          document.documentElement.style.setProperty('--ios-' + name, 'light-dark(' + colors.join(',') + ')');
        }
      },
      { once: true },
    );
  });
  await page.goto(url);
};
