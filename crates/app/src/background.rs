//! The background: passes what pages report on to every open panel, remembers it for panels
//! that open later, and counts the tabs that play for the badge and the bubble.

use glass_sound_web::chrome::{self, Port, Tab};
use glass_sound_web::object::{flag, get, id, make, set, text};
use glass_sound_web::{ignore, wait};
use js_sys::{Array, Object};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

/// The scripts every page gets.
const PAGE_SCRIPT: &str = "content.js";

type Frames = BTreeMap<i32, Object>;

thread_local! {
    /// The players of every tab, by tab and frame, as the pages described them.
    static PLAYERS: RefCell<BTreeMap<i32, Frames>> = const { RefCell::new(BTreeMap::new()) };
    static PANELS: RefCell<Vec<Port>> = const { RefCell::new(Vec::new()) };
    static LAST_COUNT: Cell<Option<usize>> = const { Cell::new(None) };
    static SAVING: Cell<bool> = const { Cell::new(false) };
}

/// The browser stops the background when nothing happens; this picks up where it left off.
pub async fn ready() {
    if let Ok(saved) = wait(chrome::stored_for_now("gsPlayers")).await {
        PLAYERS.set(read_players(&get(&saved, "gsPlayers")));
    }
    ignore(chrome::badge_background(&make(&[("color", "#8b5cf6".into())])));
    ignore(chrome::badge_text_color(&make(&[("color", "#ffffff".into())])));
    count_playing();
}

fn entries(o: &JsValue) -> Vec<(i32, JsValue)> {
    let Some(o) = o.dyn_ref::<Object>() else { return Vec::new() };
    let pair = |e: JsValue| {
        let e = Array::from(&e);
        Some((e.get(0).as_string()?.parse().ok()?, e.get(1)))
    };
    Object::entries(o).iter().filter_map(pair).collect()
}
fn read_players(saved: &JsValue) -> BTreeMap<i32, Frames> {
    let frames = |f: JsValue| entries(&f).into_iter().map(|(id, s)| (id, s.unchecked_into())).collect();
    entries(saved).into_iter().map(|(tab, f)| (tab, frames(f))).collect()
}
fn write_frames(frames: &Frames) -> JsValue {
    let o = make(&[]);
    frames.iter().for_each(|(id, state)| set(&o, &id.to_string(), state));
    o
}

/// In memory only: the browser forgets it when it closes. At most once every second or so.
fn save_soon() {
    if SAVING.replace(true) {
        return;
    }
    spawn_local(async {
        let _ = wait(Ok(sleep(1500))).await;
        SAVING.set(false);
        let all = make(&[]);
        PLAYERS.with_borrow(|p| p.iter().for_each(|(tab, frames)| set(&all, &tab.to_string(), write_frames(frames))));
        ignore(chrome::store_for_now(&make(&[("gsPlayers", all)])));
    });
}
fn sleep(ms: i32) -> js_sys::Promise {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(f: &js_sys::Function, ms: i32);
    }
    js_sys::Promise::new(&mut |done, _| set_timeout(&done, ms))
}

fn forget(tab: i32) {
    if PLAYERS.with_borrow_mut(|p| p.remove(&tab)).is_some() {
        save_soon();
    }
}

// ---------- pages and panels ----------
/// A page reports a player, or that it is gone. The answer tells it whether a panel is open.
pub fn page_says(message: &JsValue, sender: &JsValue) -> JsValue {
    let tab = get(sender, "tab");
    let kind = text(message, "type");
    let (Some(tab_id), Some(frame)) = (id(&tab, "id"), id(sender, "frameId")) else { return JsValue::NULL };
    let state = get(message, "state");
    PLAYERS.with_borrow_mut(|players| match kind.as_str() {
        "gs-state" => {
            // a report without a picture keeps the one from before
            let known = players.entry(tab_id).or_default().entry(frame).or_default();
            let _ = Object::assign(known, state.unchecked_ref());
        }
        _ => {
            if let Some(frames) = players.get_mut(&tab_id) {
                frames.remove(&frame);
                if frames.is_empty() {
                    players.remove(&tab_id);
                }
            }
        }
    });
    save_soon();
    let news = make(&[("type", kind.into()), ("tab", tab), ("frameId", frame.into()), ("state", state)]);
    let listening = PANELS.with_borrow_mut(|panels| {
        panels.retain(|p| p.post(&news).is_ok());
        !panels.is_empty()
    });
    make(&[("listening", listening.into())])
}

/// A panel opened: it gets every player known, and the tabs that have one report again.
/// (The other tabs are never woken up.)
pub fn panel_opened(port: Port) {
    let gone = port.clone();
    port.on_disconnect().listen(Closure::<dyn FnMut()>::new(move || {
        PANELS.with_borrow_mut(|panels| panels.retain(|p| p != &gone));
    }));
    let items: Array = PLAYERS.with_borrow(|players| {
        players.iter().map(|(tab, f)| make(&[("id", (*tab).into()), ("frames", write_frames(f))])).collect()
    });
    if port.post(&make(&[("type", "gs-snapshot".into()), ("items", items.into())])).is_err() {
        return;
    }
    PANELS.with_borrow_mut(|panels| panels.push(port));
    spawn_local(async {
        let mut ask: BTreeSet<i32> = PLAYERS.with_borrow(|p| p.keys().copied().collect());
        ask.extend(chrome::tabs(&make(&[("audible", true.into())])).await.iter().map(|t| t.id));
        ask.into_iter().for_each(|tab| spawn_local(ask_for_news(tab)));
    });
}

/// Asks a tab to report; one that doesn't have the script yet gets it now.
async fn ask_for_news(tab: i32) {
    let ask = make(&[("type", "gs-report".into())]);
    if wait(chrome::send_to_tab(tab, &ask, &chrome::no_options())).await.is_ok() {
        return;
    }
    if wait(chrome::run_file(tab, None, true, PAGE_SCRIPT)).await.is_err() && wait(chrome::get_tab(tab)).await.is_err() {
        forget(tab);
    }
}

// ---------- the browser ----------
fn count_playing() {
    spawn_local(async {
        let n = chrome::tabs(&make(&[("audible", true.into())])).await.len();
        let label = if n > 0 { n.to_string() } else { String::new() };
        ignore(chrome::badge_text(&make(&[("text", label.into())])));
        if LAST_COUNT.replace(Some(n)) != Some(n) {
            ignore(chrome::store(&make(&[("gsPlaying", (n as f64).into())])));
        }
    });
}
pub fn tab_changed(tab: i32, change: &JsValue) {
    if !get(change, "audible").is_undefined() {
        count_playing();
    }
    if text(change, "status") == "loading" && flag(change, "url") {
        forget(tab); // another page: it reports again when it plays
    }
    // back on a normal site: the toolbar button opens the bubble's window again
    if ["http:", "https:", "file:"].iter().any(|s| text(change, "url").starts_with(s)) {
        ignore(chrome::set_popup(&make(&[("tabId", tab.into()), ("popup", "".into())])));
    }
}
pub fn tab_closed(tab: i32) {
    forget(tab);
    count_playing();
}

/// Right after installing, the tabs that were open already get the bubble too.
pub async fn add_to_open_tabs() {
    for tab in chrome::tabs(&chrome::no_options()).await.iter().filter(|t| t.reachable()) {
        ignore(chrome::run_file(tab.id, None, true, PAGE_SCRIPT));
    }
}

pub async fn toolbar_clicked(tab: &JsValue) {
    let Some(tab) = Tab::read(tab) else { return };
    let toggle = || async {
        let top = make(&[("frameId", 0.into())]);
        let answer = wait(chrome::send_to_tab(tab.id, &make(&[("type", "gs-toggle".into())]), &top)).await;
        answer.is_ok_and(|a| a.is_truthy())
    };
    if toggle().await {
        return;
    }
    if wait(chrome::run_file(tab.id, None, false, PAGE_SCRIPT)).await.is_ok() && toggle().await {
        return;
    }
    // the browser's own pages and the web store can't show the bubble: the panel drops down from
    // the toolbar button (the browser opens and closes it by itself on the next clicks)
    let popup = make(&[("tabId", tab.id.into()), ("popup", "panel.html?drop".into())]);
    let here = make(&[("windowId", tab.window.into())]);
    if wait(chrome::set_popup(&popup)).await.is_ok() && wait(chrome::open_popup(&here)).await.is_ok() {
        return;
    }
    // older versions can't open it by themselves: a small window instead
    ignore(chrome::open_window(&make(&[
        ("url", chrome::url("panel.html").into()),
        ("type", "popup".into()),
        ("width", 410.into()),
        ("height", 720.into()),
    ])));
}
