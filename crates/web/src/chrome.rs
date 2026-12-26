//! The browser's extension functions (`chrome.*`).

use crate::object::{dig, flag, get, id, make, text};
use js_sys::{Array, Function, Object, Promise};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["chrome", "runtime"], js_name = getURL)]
    pub fn url(path: &str) -> String;
    #[wasm_bindgen(js_namespace = ["chrome", "runtime"], js_name = sendMessage, catch)]
    pub fn send(message: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "runtime"], js_name = connect, catch)]
    pub fn connect(info: &JsValue) -> Result<Port, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = query, catch)]
    pub fn query_tabs(filter: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = get, catch)]
    pub fn get_tab(id: i32) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = update, catch)]
    pub fn update_tab(id: i32, change: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = sendMessage, catch)]
    pub fn send_to_tab(id: i32, message: &JsValue, options: &JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "windows"], js_name = update, catch)]
    pub fn update_window(id: i32, change: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "windows"], js_name = create, catch)]
    pub fn open_window(options: &JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "scripting"], js_name = executeScript, catch)]
    fn execute_script(what: &JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "storage", "local"], js_name = get, catch)]
    pub fn stored(keys: &Array) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "storage", "local"], js_name = set, catch)]
    pub fn store(values: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "storage", "session"], js_name = get, catch)]
    pub fn stored_for_now(key: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "storage", "session"], js_name = set, catch)]
    pub fn store_for_now(values: &JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "action"], js_name = setBadgeText, catch)]
    pub fn badge_text(details: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "action"], js_name = setBadgeBackgroundColor, catch)]
    pub fn badge_background(details: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "action"], js_name = setBadgeTextColor, catch)]
    pub fn badge_text_color(details: &JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(js_namespace = ["chrome", "action"], js_name = setPopup, catch)]
    pub fn set_popup(details: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "action"], js_name = openPopup, catch)]
    pub fn open_popup(options: &JsValue) -> Result<Promise, JsValue>;

    /// The line between the panel and the background.
    #[derive(Clone, PartialEq)]
    pub type Port;
    #[wasm_bindgen(method, js_name = postMessage, catch)]
    pub fn post(this: &Port, message: &JsValue) -> Result<(), JsValue>;
    #[wasm_bindgen(method, getter, js_name = onMessage)]
    pub fn on_message(this: &Port) -> ChromeEvent;
    #[wasm_bindgen(method, getter, js_name = onDisconnect)]
    pub fn on_disconnect(this: &Port) -> ChromeEvent;

    /// Something the browser tells about, like `chrome.tabs.onRemoved`.
    pub type ChromeEvent;
    #[wasm_bindgen(method, js_name = addListener)]
    fn add_listener(this: &ChromeEvent, f: &Function);
}

impl ChromeEvent {
    /// Calls `f` every time, for as long as this page lives.
    pub fn listen<T: ?Sized + wasm_bindgen::closure::WasmClosure>(&self, f: Closure<T>) {
        self.add_listener(f.as_ref().unchecked_ref());
        f.forget();
    }
}

/// `chrome.<path>`, like `event("tabs.onRemoved")`.
pub fn event(path: &str) -> ChromeEvent {
    dig(&get(&js_sys::global(), "chrome"), path).unchecked_into()
}

/// Is this an extension page that may look at tabs? (Not when the panel is opened as a plain file.)
pub fn is_here() -> bool {
    dig(&js_sys::global(), "chrome.tabs").is_object()
}
/// False once the extension was reloaded or removed: this copy can't reach it any more.
pub fn connected() -> bool {
    dig(&js_sys::global(), "chrome.runtime.id").is_truthy()
}

/// Runs one of the extension's own script files in a tab.
pub fn run_file(tab: i32, frame: Option<i32>, all_frames: bool, file: &str) -> Result<Promise, JsValue> {
    let target = make(&[("tabId", tab.into())]);
    if let Some(f) = frame {
        crate::object::set(&target, "frameIds", Array::of1(&f.into()));
    }
    if all_frames {
        crate::object::set(&target, "allFrames", true);
    }
    execute_script(&make(&[("target", target), ("files", Array::of1(&file.into()).into())]))
}

/// The `{}` for functions that want options.
pub fn no_options() -> JsValue {
    Object::new().into()
}

/// A browser tab, as far as Glass Sound cares.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub id: i32,
    pub window: i32,
    pub title: String,
    pub url: String,
    pub icon: String,
    pub audible: bool,
    pub muted: bool,
    pub discarded: bool,
}

impl Tab {
    pub fn read(tab: &JsValue) -> Option<Tab> {
        Some(Tab {
            id: id(tab, "id")?,
            window: id(tab, "windowId").unwrap_or(-1),
            title: text(tab, "title"),
            url: text(tab, "url"),
            icon: text(tab, "favIconUrl"),
            audible: flag(tab, "audible"),
            muted: dig(tab, "mutedInfo.muted").is_truthy(),
            discarded: flag(tab, "discarded"),
        })
    }
    /// Can a script run there? (Not on the browser's own pages, nor in a tab put to sleep.)
    pub fn reachable(&self) -> bool {
        !self.discarded && ["http:", "https:", "file:"].iter().any(|s| self.url.starts_with(s))
    }
}

/// The tabs that fit `filter`.
pub async fn tabs(filter: &JsValue) -> Vec<Tab> {
    match crate::wait(query_tabs(filter)).await {
        Ok(list) => Array::from(&list).iter().filter_map(|t| Tab::read(&t)).collect(),
        Err(_) => Vec::new(),
    }
}
