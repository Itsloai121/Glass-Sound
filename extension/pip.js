// Run by the panel's picture in picture button, so it still counts as your click.
// The browser gives the panel the value of this last line.
window.__glassSound?.pip() ?? { ok: false };
