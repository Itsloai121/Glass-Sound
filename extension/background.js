// Passes the browser's events on to the Rust code (app.js + app_bg.wasm). The browser wants
// every listener in place right away, so they wait here for Rust to be ready.
import init, * as rust from './app.js';

const ready = init({ module_or_path: new URL('app_bg.wasm', import.meta.url) }).then(() => rust.background_ready());
const on = (event, f) => event.addListener((...args) => { ready.then(() => f(...args)); });

on(chrome.runtime.onInstalled, rust.installed);
on(chrome.runtime.onStartup, () => {}); // starts the background with the browser, for the badge
on(chrome.action.onClicked, rust.toolbar_clicked);
on(chrome.tabs.onUpdated, rust.tab_changed);
on(chrome.tabs.onRemoved, rust.tab_closed);
on(chrome.runtime.onConnect, (port) => { if (port.name === 'gs-panel') rust.panel_opened(port); });

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (!sender.tab || (message?.type !== 'gs-state' && message?.type !== 'gs-gone')) return;
  ready.then(() => respond(rust.page_says(message, sender)));
  return true; // the answer comes later
});
