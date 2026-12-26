// Brings Glass Sound's Rust code (page.js + page_bg.wasm) into a page and passes the
// browser's messages on to it. The code is only loaded where it is needed: for the bubble in
// the main page, and for watching players as soon as something makes sound.
(() => {
  const old = window.__glassSound;
  if (old) {
    if (old.alive()) { old.refresh(); return; }
    old.shutdown();
  }
  if (!(document.documentElement instanceof HTMLElement)) return; // a picture or data file

  let rust = null;
  const once = (f) => { let started; return () => (started ??= f()); };
  const load = once(async () => {
    const code = await import(chrome.runtime.getURL('page.js'));
    await code.default({ module_or_path: chrome.runtime.getURL('page_bg.wasm') });
    return (rust = code);
  });
  const watcher = once(async () => { (await load()).start_watcher(); return rust; });
  const bubble = once(async () => { await (await load()).start_bubble(); return rust; });
  const failed = (e) => console.debug('Glass Sound could not start here:', e);

  const makesSound = (m) => !m.paused && !m.ended && !m.muted && m.volume > 0;
  const somethingPlays = () => [...document.querySelectorAll('video, audio')].some(makesSound);
  const WAKE = ['play', 'playing', 'volumechange'];
  const wake = (e) => { if (e.target instanceof HTMLMediaElement && makesSound(e.target)) watch(); };
  let watching = false;
  function watch() {
    watching = true;
    WAKE.forEach((name) => document.removeEventListener(name, wake, true)); // Rust listens from here on
    return watcher().catch(failed);
  }

  window.__glassSound = {
    alive: () => !!chrome.runtime?.id,
    refresh: () => { if (watching || somethingPlays()) watch().then((r) => r?.refresh()); },
    pip: () => rust?.pip(),
    shutdown() {
      WAKE.forEach((name) => document.removeEventListener(name, wake, true));
      rust?.shutdown();
    },
  };

  chrome.runtime.onMessage.addListener((message, _sender, respond) => {
    switch (message?.type) {
      case 'gs-report': window.__glassSound.refresh(); break;
      case 'gs-cmd': if (watching) rust?.command(message.cmd, message.value); break;
      case 'gs-toggle': bubble().then((r) => r.toggle_bubble()).catch(failed); break;
      default: return;
    }
    respond({ ok: true });
  });

  WAKE.forEach((name) => document.addEventListener(name, wake, true));
  if (somethingPlays()) watch();
  if (window === window.top) {
    // a tab opened in the background gets its bubble when you first look at it
    const start = () => {
      if (document.hidden) document.addEventListener('visibilitychange', start, { once: true });
      else bubble().catch(failed);
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
    else start();
  }
})();
