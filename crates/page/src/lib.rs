//! The part of Glass Sound that runs inside web pages. `content.js` loads it and passes the
//! browser's messages on.

mod bubble;
mod watcher;

use js_sys::Promise;
use wasm_bindgen::prelude::*;

/// Starts looking for videos and songs in this page.
#[wasm_bindgen]
pub fn start_watcher() {
    watcher::start();
}
/// Tells the panel everything again.
#[wasm_bindgen]
pub fn refresh() {
    watcher::with(|w| w.report_everything());
}
/// Does what a button in the panel asks for.
#[wasm_bindgen]
pub fn command(name: &str, value: JsValue) {
    watcher::with(|w| w.command(name, &value));
}
/// Puts the video in a small window on top of everything, or takes it back.
#[wasm_bindgen]
pub fn pip() -> Promise {
    watcher::pip()
}
/// Shows the floating bubble.
#[wasm_bindgen]
pub async fn start_bubble() {
    bubble::start().await;
}
#[wasm_bindgen]
pub fn toggle_bubble() {
    bubble::toggle();
}
/// Takes everything away again: a newer copy of the extension is taking over.
#[wasm_bindgen]
pub fn shutdown() {
    watcher::stop();
    bubble::stop();
}
