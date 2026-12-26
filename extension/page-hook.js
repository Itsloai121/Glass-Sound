// Glass Sound: runs in the page itself.
// 1) Some sites play sound with an <audio> element that is never added to the page
//    (new Audio()). We park those in a hidden box so the extension can find them.
// 2) Sites tell the browser what their "previous / next track" keys do (Media Session).
//    We remember those so the panel's ⏮ ⏭ buttons do exactly what the site's own buttons do.
// Playback itself is never changed.
(() => {
  if (window.__glassSoundHook) return;
  window.__glassSoundHook = true;

  const originalPlay = HTMLMediaElement.prototype.play;
  let box = null;
  HTMLMediaElement.prototype.play = function (...args) {
    try {
      if (!this.isConnected && document.documentElement) {
        if (!box || !box.isConnected) {
          box = document.createElement('div');
          box.hidden = true;
          box.setAttribute('data-glass-sound', '');
          document.documentElement.appendChild(box);
        }
        box.appendChild(this);
      }
    } catch {}
    return originalPlay.apply(this, args);
  };

  const handlers = new Map();
  if (window.MediaSession && MediaSession.prototype.setActionHandler) {
    const originalSet = MediaSession.prototype.setActionHandler;
    MediaSession.prototype.setActionHandler = function (action, handler) {
      try {
        if (typeof handler === 'function') handlers.set(action, handler);
        else handlers.delete(action);
      } catch {}
      return originalSet.call(this, action, handler);
    };
  }

  // The extension asks which actions exist, and asks us to run one.
  document.addEventListener('__gs_ask', () => {
    document.dispatchEvent(new CustomEvent('__gs_actions', { detail: [...handlers.keys()].join(',') }));
  });
  document.addEventListener('__gs_cmd', (e) => {
    const action = String(e.detail || '');
    const handler = handlers.get(action);
    if (handler) { try { handler({ action }); } catch {} }
  });
})();
