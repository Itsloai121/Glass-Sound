//! What the page side and the panel side share: the browser's extension functions, and small
//! helpers for JavaScript objects, events and timers.

pub mod chrome;
pub mod events;
pub mod object;
pub mod player;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

pub fn window() -> web_sys::Window {
    web_sys::window().expect("runs in a page")
}
pub fn document() -> web_sys::Document {
    window().document().expect("a page has a document")
}
/// Milliseconds, like the times pages report.
pub fn now() -> f64 {
    js_sys::Date::now()
}

/// Lets something run that may fail without harm (the tab was closed, the page went away).
pub fn ignore(promise: Result<js_sys::Promise, JsValue>) {
    if let Ok(p) = promise {
        spawn_local(async move {
            let _ = JsFuture::from(p).await;
        });
    }
}

/// Waits for a promise that may not even start.
pub async fn wait(promise: Result<js_sys::Promise, JsValue>) -> Result<JsValue, JsValue> {
    JsFuture::from(promise?).await
}
