//! The floating bubble on every page. Click it to open the panel as a floating window; drag
//! it to move it (it springs to the nearest side).

mod border;

use border::Border;
use glass_sound_core::place::{self, Side, Spot, View};
use glass_sound_web::events::{Alarm, Listener};
use glass_sound_web::object::{flag, get, make, number, text};
use glass_sound_web::{chrome, document, ignore, wait, window};
use js_sys::Array;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys::{
    CssStyleDeclaration, HtmlElement, HtmlIFrameElement, KeyboardEvent, MessageEvent, PointerEvent, ShadowRootInit,
    ShadowRootMode,
};

const ROOT: &str = "glass-sound-root";
/// The panel is kept this long after closing, so opening it again is instant.
const KEEP_PANEL: i32 = 30_000;

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    /// Where the pointer went down, and where the bubble was.
    from: (f64, f64),
    bubble: (f64, f64),
    moved: bool,
}

struct Bubble {
    host: HtmlElement,
    wrap: HtmlElement,
    win: HtmlElement,
    clip: HtmlElement,
    button: HtmlElement,
    count: HtmlElement,
    border: Border,
    /// The panel, while it is loaded.
    frame: RefCell<Option<HtmlIFrameElement>>,
    site: String,
    hidden_sites: RefCell<Vec<String>>,
    spot: Cell<Spot>,
    at: Cell<(f64, f64)>,
    open: Cell<bool>,
    drag: Cell<Option<Drag>>,
    drop_panel: Alarm,
    /// Clicks and keys on the page, heard only while the window is open.
    outside: RefCell<Vec<Listener>>,
    listeners: RefCell<Vec<Listener>>,
}

thread_local! {
    static BUBBLE: RefCell<Option<Rc<Bubble>>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&Bubble) -> T) -> Option<T> {
    let bubble = BUBBLE.with_borrow(Clone::clone)?;
    Some(f(&bubble))
}

pub fn toggle() {
    with(|b| b.show(!b.open.get()));
}

pub fn stop() {
    if let Some(b) = BUBBLE.take() {
        b.border.stop();
        b.host.remove();
    }
}

pub async fn start() {
    let keys = Array::of3(&"gsPos".into(), &"gsHidden".into(), &"gsPlaying".into());
    let Ok(saved) = wait(chrome::stored(&keys)).await else { return };
    if BUBBLE.with_borrow(Option::is_some) {
        return;
    }
    let Ok(bubble) = build() else { return };
    let bubble = Rc::new(bubble);
    if let Some(spot) = read_spot(&get(&saved, "gsPos")) {
        bubble.spot.set(spot);
    }
    bubble.hidden_sites.replace(read_sites(&get(&saved, "gsHidden")));
    BUBBLE.set(Some(bubble.clone()));

    bubble.mark_hidden();
    // it stands at its spot right away, without flying in from the corner
    bubble.layout();
    bubble.button.get_bounding_client_rect();
    let _ = bubble.button.class_list().remove_1("instant");
    bubble.set_playing(number(&saved, "gsPlaying").unwrap_or(0.0));
    bubble.listeners.replace(listen(&bubble));

    chrome::event("storage.onChanged").listen(Closure::<dyn FnMut(JsValue, JsValue)>::new(|changes, area: JsValue| {
        if area == "local" {
            with(|b| b.settings_changed(&changes));
        }
    }));
}

fn build() -> Result<Bubble, JsValue> {
    let doc = document();
    let leftovers = doc.query_selector_all(ROOT)?; // from before the extension was reloaded
    for i in 0..leftovers.length() {
        if let Some(e) = leftovers.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
            e.remove();
        }
    }
    let host: HtmlElement = doc.create_element(ROOT)?.dyn_into()?;
    host.style().set_css_text("all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;");
    let root = host.attach_shadow(&ShadowRootInit::new(ShadowRootMode::Closed))?;
    root.set_inner_html(concat!("<style>", include_str!("bubble.css"), "</style>", include_str!("bubble.html")));
    doc.document_element().ok_or("no page")?.append_child(&host)?;
    let find = |name: &str| -> Result<HtmlElement, JsValue> {
        Ok(root.query_selector(name)?.ok_or("part missing")?.dyn_into::<HtmlElement>()?)
    };
    let site = window().location().hostname()?;
    Ok(Bubble {
        wrap: find(".wrap")?,
        win: find(".win")?,
        clip: find(".clip")?,
        button: find(".bubble")?,
        count: find(".count")?,
        border: Border::new(find(".wave")?.dyn_into()?, find(".halo")?),
        host,
        frame: RefCell::new(None),
        site: if site.is_empty() { "this page".into() } else { site },
        hidden_sites: RefCell::default(),
        spot: Cell::default(),
        at: Cell::default(),
        open: Cell::new(false),
        drag: Cell::new(None),
        drop_panel: Alarm::new(|| {
            with(|b| {
                if !b.open.get() {
                    if let Some(f) = b.frame.take() {
                        f.remove();
                    }
                }
            });
        }),
        outside: RefCell::default(),
        listeners: RefCell::default(),
    })
}

fn listen(b: &Bubble) -> Vec<Listener> {
    let doc = document();
    let on = |name, f: fn(&Bubble, &PointerEvent)| {
        Listener::new(&b.button, name, move |e| {
            if let Some(e) = e.dyn_ref::<PointerEvent>() {
                with(|b| f(b, e));
            }
        })
    };
    let full_screen = |_| {
        with(|b| {
            let doc = document();
            let on = flag(&doc, "fullscreenElement") || flag(&doc, "webkitFullscreenElement");
            b.wrap.class_list().toggle_with_force("fs", on)
        });
    };
    vec![
        on("pointerenter", |b, _| b.preload()),
        on("pointerdown", Bubble::drag_start),
        on("pointermove", Bubble::drag_move),
        on("pointerup", Bubble::drag_end),
        on("pointercancel", Bubble::drag_end),
        Listener::new(&b.button, "focus", |_| { with(Bubble::preload); }),
        Listener::new(&b.button, "keydown", |e| {
            if e.dyn_ref::<KeyboardEvent>().is_some_and(|k| matches!(k.key().as_str(), "Enter" | " ")) {
                e.prevent_default();
                toggle();
            }
        }),
        Listener::new(&window(), "resize", |_| { with(Bubble::layout); }),
        Listener::new(&doc, "fullscreenchange", full_screen),
        Listener::new(&doc, "webkitfullscreenchange", full_screen),
        Listener::new(&window(), "message", |e| {
            if let Some(e) = e.dyn_ref::<MessageEvent>() {
                with(|b| b.panel_says(e));
            }
        }),
    ]
}

fn view() -> View {
    let size = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    let inside = document().document_element().map_or(0, |e| e.client_width());
    View {
        w: if inside > 0 { inside.into() } else { size(window().inner_width()) },
        h: size(window().inner_height()),
    }
}

fn px(style: &CssStyleDeclaration, name: &str, v: f64) {
    let _ = style.set_property(name, &format!("{v}px"));
}

fn read_spot(saved: &JsValue) -> Option<Spot> {
    let side = match text(saved, "side").as_str() {
        "left" => Side::Left,
        "right" => Side::Right,
        _ => return None,
    };
    Some(Spot { side, y: number(saved, "y")? })
}
fn read_sites(saved: &JsValue) -> Vec<String> {
    if Array::is_array(saved) { Array::from(saved).iter().filter_map(|s| s.as_string()).collect() } else { Vec::new() }
}

impl Bubble {
    // ---------- where it is ----------
    fn move_to(&self, (x, y): (f64, f64)) {
        self.at.set((x, y));
        let _ = self.button.style().set_property("transform", &format!("translate({x}px, {y}px)"));
    }
    fn layout(&self) {
        self.move_to(self.spot.get().corner(view()));
        if self.open.get() {
            self.place_window();
        }
    }
    fn place_window(&self) {
        let w = place::window(view(), self.spot.get().side, self.at.get());
        let s = self.win.style();
        for (name, v) in [("left", w.left), ("top", w.top), ("width", w.w), ("height", w.h)] {
            px(&s, name, v);
        }
        let _ = s.set_property("transform-origin", &format!("{}px {}px", w.origin.0, w.origin.1));
        self.border.resize(w.w, w.h);
    }

    // ---------- opening and closing ----------
    fn show(&self, open: bool) {
        if !chrome::connected() {
            return stop(); // the extension was reloaded or removed
        }
        if self.open.replace(open) == open {
            return;
        }
        if open {
            self.load_panel();
            self.place_window();
            self.win.get_bounding_client_rect(); // so it starts growing from the bubble
            let _ = self.wrap.class_list().add_1("open");
            let doc = document();
            self.outside.replace(vec![
                Listener::first(&doc, "pointerdown", |e| {
                    with(|b| if !e.composed_path().includes(&b.host, 0) { b.show(false) });
                }),
                Listener::first(&doc, "keydown", |e| {
                    if e.dyn_ref::<KeyboardEvent>().is_some_and(|k| k.key() == "Escape") {
                        with(|b| b.show(false));
                    }
                }),
            ]);
        } else {
            let _ = self.wrap.class_list().remove_1("open");
            self.outside.take();
            self.drop_panel_later();
        }
        let _ = self.button.set_attribute("aria-expanded", if open { "true" } else { "false" });
        self.border.show(open);
        self.tell_visible();
    }

    /// The panel starts loading when you point at the bubble, so a click opens it at once.
    fn preload(&self) {
        if !self.open.get() && chrome::connected() {
            self.place_window();
            self.load_panel();
            self.drop_panel_later();
        }
    }
    fn load_panel(&self) {
        self.drop_panel.clear();
        if self.frame.borrow().is_some() {
            return;
        }
        let Some(frame) = document().create_element("iframe").ok().and_then(|e| e.dyn_into::<HtmlIFrameElement>().ok()) else { return };
        frame.set_title("Glass Sound");
        frame.set_src(&(chrome::url("panel.html") + "?embed=1"));
        self.frame.replace(Some(frame.clone()));
        let _ = self.clip.append_child(&frame);
    }
    fn drop_panel_later(&self) {
        self.drop_panel.clear();
        self.drop_panel.set(KEEP_PANEL);
    }

    // ---------- talking with the panel ----------
    fn tell_panel(&self, message: &JsValue) {
        if let Some(panel) = self.frame.borrow().as_ref().and_then(|f| f.content_window()) {
            let _ = panel.post_message(message, chrome::url("").trim_end_matches('/'));
        }
    }
    /// So the panel can stand still while nobody sees it.
    fn tell_visible(&self) {
        self.tell_panel(&make(&[("gs", "visible".into()), ("on", self.open.get().into())]));
    }
    fn tell_site(&self) {
        let host = self.site.as_str().into();
        self.tell_panel(&make(&[("gs", "site".into()), ("host", host), ("hidden", self.is_hidden().into())]));
    }
    fn panel_says(&self, e: &MessageEvent) {
        let panel = self.frame.borrow().as_ref().and_then(|f| f.content_window());
        let from_it = panel.is_some_and(|p| e.source().is_some_and(|s| JsValue::from(s) == JsValue::from(p)));
        if !from_it || e.origin() != chrome::url("").trim_end_matches('/') {
            return;
        }
        match text(&e.data(), "gs").as_str() {
            "ready" => {
                self.tell_site();
                self.tell_visible();
            }
            "close" => self.show(false),
            "toggle-site" => {
                let hide = !self.is_hidden();
                let mut sites = self.hidden_sites.borrow_mut();
                sites.retain(|s| *s != self.site);
                if hide {
                    sites.push(self.site.clone());
                }
                drop(sites);
                self.mark_hidden();
                self.save();
                self.tell_site();
            }
            _ => {}
        }
    }

    // ---------- what is remembered ----------
    fn is_hidden(&self) -> bool {
        self.hidden_sites.borrow().contains(&self.site)
    }
    fn mark_hidden(&self) {
        let _ = self.wrap.class_list().toggle_with_force("site-hidden", self.is_hidden());
    }
    fn save(&self) {
        let spot = self.spot.get();
        let side = if spot.side == Side::Right { "right" } else { "left" };
        let sites: Array = self.hidden_sites.borrow().iter().map(|s| JsValue::from_str(s)).collect();
        ignore(chrome::store(&make(&[
            ("gsPos", make(&[("side", side.into()), ("y", spot.y.into())])),
            ("gsHidden", sites.into()),
        ])));
    }
    /// Another tab moved the bubble or hid it on a site, or something started playing.
    fn settings_changed(&self, changes: &JsValue) {
        let new = |key| Some(get(changes, key)).filter(|c| c.is_object()).map(|c| get(&c, "newValue"));
        if let Some(n) = new("gsPlaying") {
            self.set_playing(n.as_f64().unwrap_or(0.0));
        }
        if let Some(sites) = new("gsHidden") {
            self.hidden_sites.replace(read_sites(&sites));
            self.mark_hidden();
            self.tell_site();
        }
        if let Some(spot) = new("gsPos").and_then(|p| read_spot(&p)).filter(|_| self.drag.get().is_none()) {
            self.spot.set(spot);
            self.layout();
        }
    }
    fn set_playing(&self, n: f64) {
        let on = n > 0.0;
        self.border.set_playing(on);
        let _ = self.button.class_list().toggle_with_force("playing", on);
        self.count.set_text_content(Some(&if on { n.to_string() } else { String::new() }));
        let label = if on { format!("Glass Sound: {n} playing") } else { "Open Glass Sound".into() };
        let _ = self.button.set_attribute("aria-label", &label);
    }

    // ---------- dragging ----------
    fn drag_start(&self, e: &PointerEvent) {
        if e.button() != 0 {
            return;
        }
        let from = (e.client_x().into(), e.client_y().into());
        self.drag.set(Some(Drag { pointer: e.pointer_id(), from, bubble: self.at.get(), moved: false }));
        let _ = self.button.set_pointer_capture(e.pointer_id());
    }
    fn drag_move(&self, e: &PointerEvent) {
        let Some(mut d) = self.drag.get().filter(|d| d.pointer == e.pointer_id()) else { return };
        let (dx, dy) = (f64::from(e.client_x()) - d.from.0, f64::from(e.client_y()) - d.from.1);
        if !d.moved {
            if dx.hypot(dy) < 5.0 {
                return; // still a click
            }
            d.moved = true;
            self.drag.set(Some(d));
            let _ = self.button.class_list().add_1("dragging");
            self.show(false);
        }
        self.move_to(place::hold_inside(d.bubble.0 + dx, d.bubble.1 + dy, view()));
    }
    fn drag_end(&self, e: &PointerEvent) {
        let Some(d) = self.drag.get().filter(|d| d.pointer == e.pointer_id()) else { return };
        self.drag.set(None);
        let _ = self.button.class_list().remove_1("dragging");
        if !d.moved {
            if e.type_() == "pointerup" {
                self.show(!self.open.get());
            }
            return;
        }
        let (x, y) = self.at.get();
        self.spot.set(Spot::nearest(x, y, view()));
        self.layout(); // springs to the nearest side
        self.save();
    }
}

