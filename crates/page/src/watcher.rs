//! Finds what makes sound in this page and tells the panel about it. It only reports when
//! something really happens to a player, plus a slow heartbeat while one plays *and* the
//! panel is open, so a page that is just open costs nothing.

use glass_sound_core::{art, sound::Player};
use glass_sound_web::events::{Alarm, Listener};
use glass_sound_web::object::{dig, flag, get, make, text};
use glass_sound_web::{chrome, document, ignore, now, player, wait, window};
use js_sys::{Array, Promise, WeakMap, WeakSet};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, spawn_local};
use web_sys::{
    CanvasRenderingContext2d, CustomEvent, CustomEventInit, HtmlButtonElement, HtmlCanvasElement, HtmlElement,
    HtmlMediaElement, HtmlVideoElement, PageTransitionEvent, Url,
};

const EVENTS: [&str; 12] = [
    "play", "playing", "pause", "ended", "volumechange", "loadedmetadata", "durationchange", "seeked", "ratechange",
    "emptied", "enterpictureinpicture", "leavepictureinpicture",
];
const NEXT_BUTTONS: [&str; 5] = [
    ".ytp-next-button", "ytmusic-player-bar .next-button", "[data-testid=\"control-button-skip-forward\"]",
    ".skipControl__next", "[data-testid=\"next_track_button\"]",
];
const PREV_BUTTONS: [&str; 5] = [
    ".ytp-prev-button", "ytmusic-player-bar .previous-button", "[data-testid=\"control-button-skip-back\"]",
    ".skipControl__previous", "[data-testid=\"previous_track_button\"]",
];
const HEARTBEAT: i32 = 5000;

#[wasm_bindgen]
extern "C" {
    /// Picture in picture isn't in the usual browser bindings yet.
    type CanPip;
    #[wasm_bindgen(method, js_name = requestPictureInPicture, catch)]
    fn request_pip(this: &CanPip) -> Result<Promise, JsValue>;
    #[wasm_bindgen(method, js_name = exitPictureInPicture, catch)]
    fn exit_pip(this: &CanPip) -> Result<Promise, JsValue>;
    #[wasm_bindgen(method, setter, js_name = disablePictureInPicture)]
    fn set_pip_disabled(this: &CanPip, off: bool);
}

pub struct Watcher {
    /// Players that have been heard at least once: silent ads and previews are left out.
    heard: WeakSet,
    /// When each last played.
    played: WeakMap,
    /// A picture taken from a video, when its page offers none.
    pictures: WeakMap,
    current: RefCell<Option<HtmlMediaElement>>,
    /// The picture the panel has.
    sent_art: RefCell<Option<String>>,
    /// What the page's own previous / next keys can do (page-hook.js tells).
    actions: RefCell<String>,
    /// Is the panel open somewhere?
    listening: Cell<bool>,
    soon: Alarm,
    beat: Alarm,
    _listeners: Vec<Listener>,
}

thread_local! {
    static WATCHER: RefCell<Option<Rc<Watcher>>> = const { RefCell::new(None) };
}

/// Works on the watcher, if it is running. (The page may call back in while this happens, so
/// nothing in here stays borrowed.)
pub fn with<T>(f: impl FnOnce(&Watcher) -> T) -> Option<T> {
    let watcher = WATCHER.with_borrow(Clone::clone)?;
    Some(f(&watcher))
}

pub fn start() {
    if WATCHER.with_borrow(Option::is_some) {
        return;
    }
    let doc = document();
    let mut listeners: Vec<_> = EVENTS
        .into_iter()
        .map(|name| Listener::first(&doc, name, |e| { with(|w| w.on_event(e.target())); }))
        .collect();
    listeners.push(Listener::new(&doc, "__gs_actions", |e| {
        let actions = e.dyn_ref::<CustomEvent>().and_then(|e| e.detail().as_string()).unwrap_or_default();
        with(|w| w.actions.replace(actions));
    }));
    listeners.push(Listener::new(&window(), "pagehide", |_| {
        with(|w| if w.current.borrow().is_some() { w.post(make(&[("type", "gs-gone".into())])) });
    }));
    listeners.push(Listener::new(&window(), "pageshow", |e| {
        if e.dyn_ref::<PageTransitionEvent>().is_some_and(|e| e.persisted()) {
            with(|w| w.send(true));
        }
    }));
    let watcher = Rc::new(Watcher {
        heard: WeakSet::new(),
        played: WeakMap::new(),
        pictures: WeakMap::new(),
        current: RefCell::new(None),
        sent_art: RefCell::new(None),
        actions: RefCell::new(String::new()),
        listening: Cell::new(false),
        soon: Alarm::new(|| { with(|w| w.send(false)); }),
        beat: Alarm::new(|| { with(|w| w.send(false)); }),
        _listeners: listeners,
    });
    WATCHER.set(Some(watcher.clone()));
    watcher.send(true);
}

pub fn stop() {
    drop(WATCHER.take());
}

fn audible(m: &HtmlMediaElement) -> bool {
    !m.paused() && !m.ended() && !m.muted() && m.volume() > 0.0
}

impl Watcher {
    fn on_event(&self, target: Option<web_sys::EventTarget>) {
        let Some(m) = target.and_then(|t| t.dyn_into::<HtmlMediaElement>().ok()) else { return };
        self.notice(&m);
        if self.heard.has(&m) {
            self.soon.set(120);
        }
    }
    fn notice(&self, m: &HtmlMediaElement) {
        if audible(m) {
            self.heard.add(m);
            self.played.set(m, &now().into());
        }
    }

    /// The player to show: the one that played last, and a playing one before a paused one.
    fn pick(&self) -> Option<HtmlMediaElement> {
        let all = document().query_selector_all("video, audio").ok()?;
        let mut best: Option<(bool, f64, HtmlMediaElement)> = None;
        for i in 0..all.length() {
            let Some(m) = all.get(i).and_then(|n| n.dyn_into::<HtmlMediaElement>().ok()) else { continue };
            self.notice(&m);
            if !self.heard.has(&m) {
                continue;
            }
            let playing = !m.paused() && !m.ended();
            let last = self.played.get(&m).as_f64().unwrap_or(0.0);
            if best.as_ref().is_none_or(|(p, l, _)| (playing, last) > (*p, *l)) {
                best = Some((playing, last, m));
            }
        }
        best.map(|(_, _, m)| m)
    }
    fn current_or_pick(&self) -> Option<HtmlMediaElement> {
        let current = self.current.borrow().clone();
        current.filter(|m| m.is_connected()).or_else(|| self.pick())
    }

    // ---------- telling the panel ----------
    pub fn report_everything(&self) {
        self.listening.set(true); // the panel just opened
        self.send(true);
    }

    fn send(&self, everything: bool) {
        let Some(m) = self.pick() else {
            if self.current.take().is_some() {
                self.sent_art.replace(None);
                self.post(make(&[("type", "gs-gone".into())]));
            }
            self.beat.clear();
            return;
        };
        if self.current.borrow().as_ref() != Some(&m) {
            self.current.replace(Some(m.clone()));
            self.sent_art.replace(None);
        }
        let about = dig(&window().navigator(), "mediaSession.metadata");
        let can_next = self.ask_actions().split(',').any(|a| a == "nexttrack") || find_button(&NEXT_BUTTONS).is_some();
        let or = |a: String, b: String| if a.is_empty() { b } else { a };
        let state = Player {
            paused: m.paused() || m.ended(),
            time: m.current_time(),
            duration: Some(m.duration()).filter(|d| d.is_finite()).unwrap_or(0.0),
            live: m.duration() == f64::INFINITY,
            rate: m.playback_rate(),
            volume: m.volume(),
            muted: m.muted(),
            looping: m.loop_(),
            title: or(text(&about, "title"), document().title()),
            artist: or(text(&about, "artist"), text(&about, "album")),
            artwork: self.artwork(&m, &about),
            can_next,
            can_pip: has_picture(&m) && get(&document(), "pictureInPictureEnabled") != JsValue::FALSE,
            pip: in_pip(&m),
            at: now(),
        };
        let new_art = everything || self.sent_art.borrow().as_ref() != Some(&state.artwork);
        self.post(make(&[("type", "gs-state".into()), ("state", player::write(&state, new_art))]));
        if new_art {
            self.sent_art.replace(Some(state.artwork));
        }
        self.keep_beating(!state.paused);
    }

    fn keep_beating(&self, playing: bool) {
        if playing && self.listening.get() {
            self.beat.set(HEARTBEAT);
        } else {
            self.beat.clear();
        }
    }

    fn post(&self, message: JsValue) {
        if !chrome::connected() {
            return stop();
        }
        let sent = chrome::send(&message);
        spawn_local(async move {
            let Ok(reply) = wait(sent).await else { return };
            with(|w| {
                w.listening.set(flag(&reply, "listening"));
                let playing = w.current.borrow().as_ref().is_some_and(|m| !m.paused());
                w.keep_beating(playing);
            });
        });
    }

    // ---------- doing what the panel asks ----------
    pub fn command(&self, name: &str, value: &JsValue) {
        let Some(m) = self.current_or_pick() else { return };
        let n = value.as_f64();
        match (name, n) {
            ("toggle", _) if m.paused() || m.ended() => ignore(m.play()),
            ("toggle" | "pause", _) => drop(m.pause()),
            ("seek", Some(t)) if m.duration().is_finite() => m.set_current_time(t.clamp(0.0, m.duration())),
            ("skip", Some(by)) => m.set_current_time((m.current_time() + by).max(0.0)),
            ("next" | "prev", _) => {
                self.track(name, &m);
                spawn_local(async {
                    let _ = wait(Ok(sleep(900))).await; // pick up the new song or video
                    with(|w| w.send(true));
                });
            }
            ("volume", Some(v)) => {
                m.set_volume(v.clamp(0.0, 1.0));
                if v > 0.0 && m.muted() {
                    m.set_muted(false);
                }
            }
            ("unmute", _) => m.set_muted(false),
            ("loop", _) => m.set_loop(value.is_truthy()),
            _ => {}
        }
        self.soon.set(120);
    }

    fn track(&self, name: &str, m: &HtmlMediaElement) {
        let next = name == "next";
        let action = if next { "nexttrack" } else { "previoustrack" };
        if self.ask_actions().split(',').any(|a| a == action) {
            say("__gs_cmd", action);
        } else if let Some(b) = find_button(if next { &NEXT_BUTTONS } else { &PREV_BUTTONS }) {
            b.click();
        } else if !next {
            m.set_current_time(0.0); // no previous track: this one again
        }
    }

    /// page-hook.js answers right away, while the question is still being asked.
    fn ask_actions(&self) -> String {
        self.actions.replace(String::new());
        say("__gs_ask", "");
        self.actions.borrow().clone()
    }

    // ---------- the picture ----------
    fn artwork(&self, m: &HtmlMediaElement, about: &JsValue) -> String {
        let offered = get(about, "artwork");
        if Array::is_array(&offered) {
            let best = Array::from(&offered).iter().rev().max_by_key(|a| art::pixels(&text(a, "sizes")));
            if let Some(src) = best.map(|a| text(&a, "src")).filter(|s| !s.is_empty()) {
                return full_address(&src);
            }
        }
        let here = window().location();
        if let Ok(url) = here.href().and_then(|h| Url::new(&h)) {
            if let Some(id) = art::youtube_id(&url.hostname(), &url.pathname(), url.search_params().get("v").as_deref()) {
                return format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg");
            }
        }
        let poster = m.get_attribute("poster").unwrap_or_default();
        if !poster.is_empty() {
            return full_address(&poster);
        }
        const META: &str = "meta[property=\"og:image\"], meta[name=\"og:image\"], meta[name=\"twitter:image\"], meta[property=\"twitter:image\"]";
        let meta = document().query_selector(META).ok().flatten().and_then(|e| e.get_attribute("content")).unwrap_or_default();
        if !meta.is_empty() {
            return full_address(&meta);
        }
        self.picture_of(m).unwrap_or_default()
    }

    /// A small picture of the video itself. Protected videos and ones from other sites refuse.
    fn picture_of(&self, m: &HtmlMediaElement) -> Option<String> {
        let video = m.dyn_ref::<HtmlVideoElement>()?;
        if m.ready_state() < 2 || video.video_width() == 0 {
            return None;
        }
        let kept = self.pictures.get(m);
        if text(&kept, "of") == m.current_src() {
            return get(&kept, "url").as_string();
        }
        let draw = || -> Result<String, JsValue> {
            let canvas: HtmlCanvasElement = document().create_element("canvas")?.dyn_into()?;
            canvas.set_width(320);
            canvas.set_height(320 * video.video_height() / video.video_width());
            let ctx = canvas.get_context("2d")?.ok_or("no canvas")?.dyn_into::<CanvasRenderingContext2d>()?;
            ctx.draw_image_with_html_video_element_and_dw_and_dh(video, 0.0, 0.0, canvas.width().into(), canvas.height().into())?;
            canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &0.7.into())
        };
        let url = draw().unwrap_or_default();
        let keep = make(&[("of", m.current_src().into()), ("url", url.as_str().into())]);
        self.pictures.set(m, keep.unchecked_ref());
        Some(url)
    }
}

fn full_address(address: &str) -> String {
    window().location().href().and_then(|here| Url::new_with_base(address, &here)).map(|u| u.href()).unwrap_or_default()
}

/// A word to page-hook.js, which runs in the page itself.
fn say(event: &str, detail: &str) {
    let init = CustomEventInit::new();
    init.set_detail(&detail.into());
    if let Ok(e) = CustomEvent::new_with_event_init_dict(event, &init) {
        let _ = document().dispatch_event(&e);
    }
}

/// The site's own button, if it can be seen and used.
fn find_button(names: &[&str]) -> Option<HtmlElement> {
    names.iter().find_map(|name| {
        let b = document().query_selector(name).ok()??.dyn_into::<HtmlElement>().ok()?;
        let off = b.dyn_ref::<HtmlButtonElement>().is_some_and(|b| b.disabled())
            || b.get_attribute("aria-disabled").as_deref() == Some("true");
        (b.offset_parent().is_some() && !off).then_some(b)
    })
}

fn sleep(ms: i32) -> Promise {
    Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    })
}

// ---------- picture in picture ----------
fn has_picture(m: &HtmlMediaElement) -> bool {
    m.dyn_ref::<HtmlVideoElement>().is_some_and(|v| v.video_width() > 0)
}
fn in_pip(m: &HtmlMediaElement) -> bool {
    let me: &JsValue = m.as_ref();
    get(&document(), "pictureInPictureElement") == *me || get(&m.get_root_node(), "pictureInPictureElement") == *me
}

/// Called straight from the click on the panel's button: browsers only open picture in picture
/// right after a real click, so the request goes out before anything is waited for.
pub fn pip() -> Promise {
    let answer = |ok: bool, pip: bool| make(&[("ok", ok.into()), ("pip", pip.into())]);
    let Some(m) = with(|w| w.current_or_pick()).flatten().filter(has_picture) else {
        return Promise::resolve(&answer(false, false));
    };
    let asked = if in_pip(&m) {
        document().unchecked_ref::<CanPip>().exit_pip()
    } else {
        let video = m.unchecked_ref::<CanPip>();
        if flag(&m, "disablePictureInPicture") {
            video.set_pip_disabled(false); // some sites switch it off
        }
        video.request_pip()
    };
    future_to_promise(async move {
        let ok = wait(asked).await.is_ok();
        with(|w| w.soon.set(120));
        Ok(answer(ok, in_pip(&m)))
    })
}
