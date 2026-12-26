//! The part of Glass Sound that belongs to the browser: the panel with a card per tab, and
//! the background that connects the pages with it.

mod background;
mod icons;
mod panel;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn start_panel() {
    panel::start();
}

// `background.js` hears the browser's events and calls these.

#[wasm_bindgen]
pub async fn background_ready() {
    background::ready().await;
}
#[wasm_bindgen]
pub async fn installed() {
    background::add_to_open_tabs().await;
}
#[wasm_bindgen]
pub async fn toolbar_clicked(tab: JsValue) {
    background::toolbar_clicked(&tab).await;
}
#[wasm_bindgen]
pub fn page_says(message: &JsValue, sender: &JsValue) -> JsValue {
    background::page_says(message, sender)
}
#[wasm_bindgen]
pub fn panel_opened(port: glass_sound_web::chrome::Port) {
    background::panel_opened(port);
}
#[wasm_bindgen]
pub fn tab_changed(id: i32, change: &JsValue) {
    background::tab_changed(id, change);
}
#[wasm_bindgen]
pub fn tab_closed(id: i32) {
    background::tab_closed(id);
}
