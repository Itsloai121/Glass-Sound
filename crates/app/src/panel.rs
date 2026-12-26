//! The panel: one glass card per tab that makes sound.

mod card;
mod demo;

use card::Card;
use glass_sound_core::sound::{self, Source};
use glass_sound_web::chrome::{self, Port, Tab};
use glass_sound_web::events::{Alarm, Listener};
use glass_sound_web::object::{flag, get, id, make, text};
use glass_sound_web::{document, ignore, now, player, wait, window};
use js_sys::Array;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, Event, HtmlElement, HtmlInputElement, KeyboardEvent, MessageEvent};

/// The progress bars move this often: a song's bar moves less than a pixel in between.
const TICK: i32 = 250;

struct Item {
    tab: Tab,
    source: Source,
    card: Option<Card>,
}

struct Panel {
    items: RefCell<BTreeMap<i32, Item>>,
    list: HtmlElement,
    empty: HtmlElement,
    summary: HtmlElement,
    mute_all: HtmlElement,
    site_toggle: HtmlElement,
    /// Inside the floating window on a page (not in a window of its own).
    embedded: bool,
    /// Dropped down from the toolbar button.
    dropped: bool,
    /// Nobody can see it now.
    resting: Cell<bool>,
    draw: Alarm,
    tick: Alarm,
}

thread_local! {
    static PANEL: RefCell<Option<&'static Panel>> = const { RefCell::new(None) };
}

fn panel() -> &'static Panel {
    PANEL.with_borrow(|p| *p).expect("started")
}

fn element(id: &str) -> HtmlElement {
    document().get_element_by_id(id).expect("in panel.html").unchecked_into()
}
fn set_text(e: &Element, text: &str) {
    if e.text_content().as_deref() != Some(text) {
        e.set_text_content(Some(text));
    }
}
fn set_class(e: &Element, name: &str, on: bool) {
    let _ = e.class_list().toggle_with_force(name, on);
}

pub fn start() {
    let opened_as = |what: &str| window().location().search().is_ok_and(|s| s.contains(what));
    let (embedded, dropped) = (opened_as("embed"), opened_as("drop"));
    // it lives as long as the page does
    let p: &'static Panel = Box::leak(Box::new(Panel {
        items: RefCell::default(),
        list: element("list"),
        empty: element("empty"),
        summary: element("summary"),
        mute_all: element("muteAll"),
        site_toggle: element("siteToggle"),
        embedded,
        dropped,
        resting: Cell::new(embedded), // the floating window starts hidden
        draw: Alarm::on_frame(|_| panel().render()),
        tick: Alarm::new(|| panel().move_bars()),
    }));
    PANEL.set(Some(p));
    let page = document().document_element().expect("a page");
    set_class(&page, "embed", embedded);
    set_class(&page, "drop", dropped);
    set_class(&page, "paused", embedded);
    p.listen();
    if chrome::is_here() {
        p.follow_tabs();
    } else {
        p.items.replace(demo::items(now()));
        p.render();
    }
    p.tell_page("ready");
}

impl Panel {
    // ---------- what the user does ----------
    fn listen(&'static self) {
        let forever = |l: Vec<Listener>| std::mem::forget(l);
        let doc = document();
        forever(vec![
            Listener::new(&self.list, "click", |e| panel().on_card(&e, Panel::clicked)),
            Listener::new(&self.list, "input", |e| panel().on_card(&e, |p, id, part| p.slide(id, part, Slide::Move))),
            Listener::new(&self.list, "change", |e| panel().on_card(&e, |p, id, part| p.slide(id, part, Slide::End))),
            // pictures don't pass their events up, so these are caught on the way down
            Listener::first(&self.list, "load", |e| card::picture_loaded(&e, true)),
            Listener::first(&self.list, "error", |e| card::picture_loaded(&e, false)),
            Listener::new(&self.list, "animationend", |e| card::animation_ended(&e)),
            Listener::new(&element("pauseAll"), "click", |_| panel().pause_all()),
            Listener::new(&self.mute_all, "click", |_| panel().mute_all()),
            Listener::new(&element("closeBtn"), "click", |_| panel().tell_page("close")),
            Listener::new(&self.site_toggle, "click", |_| panel().tell_page("toggle-site")),
            Listener::new(&doc, "keydown", |e| {
                if e.dyn_ref::<KeyboardEvent>().is_some_and(|k| k.key() == "Escape") {
                    panel().tell_page("close");
                }
            }),
            Listener::new(&doc, "visibilitychange", |_| panel().keep_ticking()),
            Listener::new(&window(), "message", |e| {
                if let Some(e) = e.dyn_ref::<MessageEvent>() {
                    panel().page_says(e);
                }
            }),
        ]);
    }

    /// Finds which card, and which button or slider on it, an event is about.
    fn on_card(&self, e: &Event, f: impl FnOnce(&Panel, i32, &Element)) {
        let part = e.target().and_then(|t| t.dyn_into::<Element>().ok()).and_then(|t| t.closest("button, input").ok()?);
        let Some(part) = part else { return };
        let card = part.closest(".card").ok().flatten().and_then(|c| c.get_attribute("data-tab"));
        if let Some(id) = card.and_then(|id| id.parse().ok()) {
            f(self, id, &part);
        }
    }

    fn clicked(&self, id: i32, part: &Element) {
        let is = |name: &str| part.class_list().contains(name);
        let mut items = self.items.borrow_mut();
        let Some(item) = items.get_mut(&id) else { return };
        let now = now();
        if is("thumb") || is("goto") {
            go_to(&item.tab);
            self.tell_page("close");
            if self.dropped {
                let _ = window().close();
            }
        } else if is("mute") {
            item.set_muted(!item.muted());
            self.draw.next_frame();
        } else if is("prev") || is("next") {
            item.command(if is("prev") { "prev" } else { "next" }, JsValue::UNDEFINED);
        } else if is("back") || is("fwd") {
            let by = if is("back") { -10.0 } else { 10.0 };
            if let Some(p) = item.source.best_mut() {
                p.move_to(p.time_at(now) + by, now);
                item.command("skip", by.into());
                item.draw_progress(now);
            }
        } else if is("play") {
            if let Some(p) = item.source.best_mut() {
                p.set_paused(!p.paused, now); // feels instant; the page confirms it
                if !p.paused {
                    item.source.active = now;
                }
                item.command("toggle", JsValue::UNDEFINED);
                self.draw.next_frame();
            }
        } else if is("loop") {
            if let Some(p) = item.source.best_mut() {
                p.looping = !p.looping;
                let on = p.looping;
                item.command("loop", on.into());
                item.draw(now);
            }
        } else if is("pip") {
            item.toggle_pip(id, now);
        }
    }

    fn slide(&self, id: i32, part: &Element, step: Slide) {
        let Some(input) = part.dyn_ref::<HtmlInputElement>() else { return };
        let mut items = self.items.borrow_mut();
        let Some(item) = items.get_mut(&id) else { return };
        let value = input.value_as_number();
        if input.class_list().contains("seekbar") {
            item.slide_time(value / 1000.0, step);
        } else if input.class_list().contains("volbar") {
            item.slide_volume(value, step);
        }
    }

    fn pause_all(&self) {
        let now = now();
        for item in self.items.borrow_mut().values_mut() {
            if let Some(p) = item.source.best_mut().filter(|p| !p.paused) {
                p.set_paused(true, now);
                item.command("pause", JsValue::UNDEFINED);
            }
        }
        self.draw.next_frame();
    }
    /// Mutes every tab, or if they all are, gives them their sound back.
    fn mute_all(&self) {
        let mut items = self.items.borrow_mut();
        let mute = items.values().any(|i| i.source.visible() && !i.muted());
        items.values_mut().filter(|i| i.source.visible()).for_each(|i| i.set_muted(mute));
        self.draw.next_frame();
    }

    // ---------- the page around it ----------
    fn tell_page(&self, what: &str) {
        if self.embedded {
            if let Ok(Some(parent)) = window().parent() {
                let _ = parent.post_message(&make(&[("gs", what.into())]), "*");
            }
        }
    }
    fn page_says(&self, e: &MessageEvent) {
        let parent = window().parent().ok().flatten().map(JsValue::from);
        if !self.embedded || e.source().map(JsValue::from) != parent {
            return;
        }
        let data = e.data();
        match text(&data, "gs").as_str() {
            "visible" => self.rest(!flag(&data, "on")),
            "site" => {
                let host = text(&data, "host");
                let what = if flag(&data, "hidden") { "Show" } else { "Hide" };
                self.site_toggle.set_text_content(Some(&format!("{what} bubble on {}", card::short_host(&host))));
                if let Some(foot) = self.site_toggle.parent_element() {
                    set_class(&foot, "show", true);
                }
            }
            _ => {}
        }
    }
    fn rest(&self, on: bool) {
        self.resting.set(on);
        if let Some(page) = document().document_element() {
            set_class(&page, "paused", on);
        }
        if !on {
            self.draw.next_frame();
        }
    }

    // ---------- drawing ----------
    fn render(&self) {
        let now = now();
        let mut items = self.items.borrow_mut();
        for item in items.values_mut().filter(|i| !i.source.visible()) {
            if let Some(card) = item.card.take() {
                card.leave();
            }
        }
        // one place knows the order; the cards only get their number, they don't move around
        let sources: BTreeMap<i32, Source> = items.iter().map(|(id, i)| (*id, i.source.clone())).collect();
        let shown = sound::in_order(&sources);
        for (place, id) in shown.iter().enumerate() {
            let Some(item) = items.get_mut(id) else { continue };
            if item.card.is_none() {
                item.card = Card::new(*id, &self.list);
            }
            if let Some(card) = &mut item.card {
                card.set_place(place);
            }
            item.draw(now);
        }
        let playing = shown.iter().filter(|id| sources[id].playing()).count();
        set_text(&self.summary, &sound::summary(playing, shown.len()));
        let all_muted = !shown.is_empty() && shown.iter().all(|id| items[id].muted());
        set_text(&self.mute_all, if all_muted { "Unmute all" } else { "Mute all" });
        set_class(&self.empty, "show", shown.is_empty());
        drop(items);
        self.keep_ticking();
    }

    fn keep_ticking(&self) {
        let seen = !self.resting.get() && !document().hidden();
        if seen && self.items.borrow().values().any(Item::moving) {
            self.tick.set(TICK);
        }
    }
    fn move_bars(&self) {
        let now = now();
        self.items.borrow_mut().values_mut().filter(|i| i.moving()).for_each(|i| i.draw_progress(now));
        self.keep_ticking();
    }

    // ---------- what the browser and the pages say ----------
    fn follow_tabs(&'static self) {
        type Updated = dyn FnMut(i32, JsValue, JsValue);
        chrome::event("tabs.onUpdated").listen(Closure::<Updated>::new(|id, change, tab| panel().tab_changed(id, &change, &tab)));
        chrome::event("tabs.onRemoved").listen(Closure::<dyn FnMut(i32)>::new(|id| {
            if let Some(card) = panel().items.borrow_mut().remove(&id).and_then(|i| i.card) {
                card.leave();
            }
            panel().draw.next_frame();
        }));
        spawn_local(async move {
            let tabs = chrome::tabs(&chrome::no_options()).await;
            for tab in tabs.iter().filter(|t| t.audible) {
                self.with_tab(tab.clone(), |i| i.source.active = now());
            }
            self.render();
            self.connect(tabs);
        });
    }

    /// The background answers with every player it knows, then has them all report again.
    fn connect(&'static self, tabs: Vec<Tab>) {
        let Ok(port) = chrome::connect(&make(&[("name", "gs-panel".into())])) else { return };
        let known = tabs.clone();
        port.on_message().listen(Closure::<dyn FnMut(JsValue, Port)>::new(move |m, _| panel().news(&m, &known)));
        port.on_disconnect().listen(Closure::<dyn FnMut()>::new(move || {
            // the browser restarted the background
            let tabs = tabs.clone();
            spawn_local(async move {
                let pause = js_sys::Promise::new(&mut |done, _| {
                    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, 400);
                });
                let _ = wait(Ok(pause)).await;
                panel().connect(tabs);
            });
        }));
    }

    fn with_tab(&self, tab: Tab, f: impl FnOnce(&mut Item)) {
        let mut items = self.items.borrow_mut();
        let id = tab.id;
        let item = items.entry(id).or_insert_with(|| Item { tab: Tab::default(), source: Source::default(), card: None });
        item.source.audible = tab.audible;
        item.source.tab_muted = tab.muted;
        item.tab = tab;
        f(item);
    }

    fn news(&self, message: &JsValue, known: &[Tab]) {
        let frame = id(message, "frameId").unwrap_or(0);
        match text(message, "type").as_str() {
            "gs-snapshot" => {
                for item in Array::from(&get(message, "items")).iter() {
                    // a tab that has closed since is left out
                    let Some(tab) = known.iter().find(|t| Some(t.id) == id(&item, "id")) else { continue };
                    let Some(frames) = get(&item, "frames").dyn_into::<js_sys::Object>().ok() else { continue };
                    self.with_tab(tab.clone(), |i| {
                        for pair in js_sys::Object::entries(&frames).iter() {
                            let pair = Array::from(&pair);
                            let Some(frame) = pair.get(0).as_string().and_then(|n| n.parse().ok()) else { continue };
                            i.report(frame, &pair.get(1), None);
                        }
                    });
                }
            }
            "gs-state" => {
                if let Some(tab) = Tab::read(&get(message, "tab")) {
                    self.with_tab(tab, |i| i.report(frame, &get(message, "state"), Some(now())));
                }
            }
            "gs-gone" => {
                let tab = id(&get(message, "tab"), "id");
                let mut items = self.items.borrow_mut();
                if let Some(item) = tab.and_then(|t| items.get_mut(&t)) {
                    item.source.frames.remove(&frame);
                }
            }
            _ => {}
        }
        self.draw.next_frame();
    }

    fn tab_changed(&self, id: i32, change: &JsValue, tab: &JsValue) {
        let Some(tab) = Tab::read(tab) else { return };
        if !self.items.borrow().contains_key(&id) && !tab.audible {
            return;
        }
        let new_page = text(change, "status") == "loading" && flag(change, "url");
        self.with_tab(tab.clone(), |i| {
            if flag(change, "audible") {
                i.source.active = now();
            }
            if new_page {
                i.source.frames.clear();
            }
        });
        if new_page && tab.reachable() {
            spawn_local(async move {
                let pause = js_sys::Promise::new(&mut |done, _| {
                    let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, 1500);
                });
                let _ = wait(Ok(pause)).await;
                ignore(chrome::send_to_tab(id, &make(&[("type", "gs-report".into())]), &chrome::no_options()));
            });
        }
        self.draw.next_frame();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Slide {
    Move,
    End,
}

fn go_to(tab: &Tab) {
    if chrome::is_here() {
        ignore(chrome::update_tab(tab.id, &make(&[("active", true.into())])));
        ignore(chrome::update_window(tab.window, &make(&[("focused", true.into())])));
    }
}

impl Item {
    fn muted(&self) -> bool {
        self.source.muted()
    }
    /// Is there a bar that moves?
    fn moving(&self) -> bool {
        self.card.is_some() && self.source.best().is_some_and(|p| !p.paused)
    }

    fn report(&mut self, frame: i32, state: &JsValue, now: Option<f64>) {
        let p = player::read(state, self.source.frames.get(&frame));
        if !p.paused {
            self.source.active = now.unwrap_or(self.source.active.max(p.at));
        }
        self.source.frames.insert(frame, p);
    }

    /// Asks the page to do something with its player.
    fn command(&self, name: &str, value: JsValue) {
        let Some(frame) = self.source.best_frame().filter(|_| chrome::is_here()) else { return };
        let message = make(&[("type", "gs-cmd".into()), ("cmd", name.into()), ("value", value)]);
        ignore(chrome::send_to_tab(self.tab.id, &message, &make(&[("frameId", frame.into())])));
    }

    fn set_muted(&mut self, on: bool) {
        if self.source.tab_muted != on {
            self.source.tab_muted = on;
            if chrome::is_here() {
                ignore(chrome::update_tab(self.tab.id, &make(&[("muted", on.into())])));
            }
        }
        if !on {
            // the player on the page may be muted too
            if let Some(p) = self.source.best_mut().filter(|p| p.muted) {
                p.muted = false;
                self.command("unmute", JsValue::UNDEFINED);
            }
        }
    }

    fn toggle_pip(&mut self, id: i32, now: f64) {
        let Some(frame) = self.source.best_frame().filter(|_| chrome::is_here()) else { return };
        let Some(p) = self.source.frames.get_mut(&frame) else { return };
        let want = !p.pip;
        p.pip = want;
        self.draw(now);
        // straight from this click: browsers only allow picture in picture right after one
        let asked = chrome::run_file(self.tab.id, Some(frame), false, "pip.js");
        spawn_local(async move {
            let answer = wait(asked).await.map(|r| get(&Array::from(&r).get(0), "result")).unwrap_or_default();
            let ok = flag(&answer, "ok");
            let mut items = panel().items.borrow_mut();
            let Some(item) = items.get_mut(&id) else { return };
            if let Some(p) = item.source.frames.get_mut(&frame) {
                p.pip = if ok { flag(&answer, "pip") } else { !want };
            }
            item.draw(glass_sound_web::now());
            if let Some(card) = item.card.as_ref().filter(|_| !ok) {
                card.shake_pip();
            }
        });
    }

    fn slide_time(&mut self, part: f64, step: Slide) {
        let (Some(p), Some(card)) = (self.source.best_mut(), &mut self.card) else { return };
        card.sliding_time = step != Slide::End;
        if p.duration <= 0.0 {
            return;
        }
        let t = part * p.duration;
        match step {
            Slide::Move => card.show_time(part, t),
            Slide::End => {
                p.move_to(t, now());
                self.command("seek", t.into());
            }
        }
    }

    /// The sound follows the slider while it moves, at most once per frame.
    fn slide_volume(&mut self, value: f64, step: Slide) {
        let Some(card) = &mut self.card else { return };
        card.sliding_volume = step != Slide::End;
        if step != Slide::Move {
            return;
        }
        card.show_volume(value);
        if let Some(p) = self.source.best_mut() {
            p.volume = value / 100.0;
            if value > 0.0 {
                p.muted = false;
            }
        }
        self.draw_sound();
        if let Some(card) = &self.card {
            card.send_volume.next_frame();
        }
    }
    fn send_volume(&self) {
        if let Some(p) = self.source.best() {
            self.command("volume", p.volume.into());
        }
    }
}
