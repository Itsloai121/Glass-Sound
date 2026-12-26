//! One card in the panel, made from the template in `panel.html`.

use super::{panel, set_class, set_text, Item};
use crate::icons;
use glass_sound_core::sound::clock;
use glass_sound_web::events::Alarm;
use glass_sound_web::{document, window};
use wasm_bindgen::prelude::*;
use web_sys::{AnimationEvent, Element, Event, HtmlButtonElement, HtmlElement, HtmlImageElement, HtmlInputElement, HtmlTemplateElement, Url};

pub struct Card {
    root: HtmlElement,
    art: HtmlImageElement,
    ambient: HtmlImageElement,
    icon: HtmlImageElement,
    big_icon: HtmlImageElement,
    host: HtmlElement,
    title: HtmlElement,
    artist: HtmlElement,
    badge: HtmlElement,
    seek_box: HtmlElement,
    seek: HtmlInputElement,
    time: HtmlElement,
    length: HtmlElement,
    play: HtmlElement,
    next: HtmlButtonElement,
    mute: HtmlElement,
    volume: HtmlInputElement,
    percent: HtmlElement,
    repeat: HtmlElement,
    pip: HtmlElement,
    /// What it shows now, to change only what is new.
    place: Option<usize>,
    shown_art: Option<String>,
    shown_playing: Option<bool>,
    shown_muted: Option<bool>,
    /// The user holds a slider: reports don't move it meanwhile.
    pub sliding_time: bool,
    pub sliding_volume: bool,
    pub send_volume: Alarm,
}

/// A web address's site, without "www.".
pub fn short_host(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}
fn host_of(url: &str) -> String {
    Url::new(url).map(|u| short_host(&u.hostname()).to_string()).unwrap_or_default()
}
fn fill(input: &HtmlInputElement, percent: f64) {
    let _ = input.style().set_property("--p", &format!("{percent}%"));
}
fn set_picture(img: &HtmlImageElement, src: &str) {
    if img.get_attribute("src").unwrap_or_default() != src {
        if src.is_empty() {
            let _ = img.remove_attribute("src");
        } else {
            img.set_src(src);
        }
    }
}
fn set_attribute(e: &Element, name: &str, value: &str) {
    let _ = e.set_attribute(name, value);
}

impl Card {
    pub fn new(tab: i32, list: &HtmlElement) -> Option<Card> {
        let template = document().get_element_by_id("cardTpl")?.dyn_into::<HtmlTemplateElement>().ok()?;
        let root: HtmlElement = template.content().first_element_child()?.clone_node_with_deep(true).ok()?.unchecked_into();
        set_attribute(&root, "data-tab", &tab.to_string());
        fn part<T: JsCast>(root: &HtmlElement, name: &str) -> Option<T> {
            root.query_selector(name).ok()??.dyn_into().ok()
        }
        let pictures = [(".prev", icons::PREV), (".next", icons::NEXT), (".back", icons::BACK), (".fwd", icons::FORWARD),
            (".goto", icons::GO_TO), (".loop", icons::LOOP), (".pip", icons::PIP)];
        for (name, svg) in pictures {
            part::<HtmlElement>(&root, name)?.set_inner_html(svg);
        }
        let card = Card {
            art: part(&root, ".art")?,
            ambient: part(&root, ".ambient")?,
            icon: part(&root, ".fav")?,
            big_icon: part(&root, ".fav-big")?,
            host: part(&root, ".host")?,
            title: part(&root, ".title")?,
            artist: part(&root, ".artist")?,
            badge: part(&root, ".badge")?,
            seek_box: part(&root, ".seek")?,
            seek: part(&root, ".seekbar")?,
            time: part(&root, ".cur")?,
            length: part(&root, ".dur")?,
            play: part(&root, ".play")?,
            next: part(&root, ".next")?,
            mute: part(&root, ".mute")?,
            volume: part(&root, ".volbar")?,
            percent: part(&root, ".volpct")?,
            repeat: part(&root, ".loop")?,
            pip: part(&root, ".pip")?,
            place: None,
            shown_art: None,
            shown_playing: None,
            shown_muted: None,
            sliding_time: false,
            sliding_volume: false,
            send_volume: Alarm::on_frame(move |_| {
                if let Some(item) = panel().items.borrow().get(&tab) {
                    item.send_volume();
                }
            }),
            root,
        };
        list.append_child(&card.root).ok()?;
        Some(card)
    }

    /// Fades out, then goes.
    pub fn leave(self) {
        set_class(&self.root, "leaving", true);
        let root = self.root;
        let remove = Closure::once_into_js(move || root.remove());
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(remove.unchecked_ref(), 600);
    }
    pub fn set_place(&mut self, place: usize) {
        if self.place.replace(place) != Some(place) {
            let _ = self.root.style().set_property("order", &place.to_string());
        }
    }
    pub fn show_time(&self, part: f64, t: f64) {
        fill(&self.seek, part * 100.0);
        set_text(&self.time, &clock(t));
    }
    pub fn show_volume(&self, percent: f64) {
        fill(&self.volume, percent);
        set_text(&self.percent, &percent.to_string());
    }
    /// It didn't work: a little shake of the button.
    pub fn shake_pip(&self) {
        set_class(&self.pip, "nope", false);
        self.pip.offset_width(); // so the shake starts over
        set_class(&self.pip, "nope", true);
    }
}

impl Item {
    pub fn draw(&mut self, now: f64) {
        let Some(card) = &mut self.card else { return };
        let (tab, player, playing) = (&self.tab, self.source.best(), self.source.playing());
        set_class(&card.root, "playing", playing);
        set_class(&card.root, "no-media", player.is_none());

        let host = host_of(&tab.url);
        let title = [player.map_or("", |p| &p.title), &tab.title, &host].into_iter().find(|t| !t.is_empty());
        set_text(&card.title, title.unwrap_or("Playing audio"));
        set_text(&card.artist, player.map_or("", |p| &p.artist));
        set_text(&card.host, &host);
        set_picture(&card.icon, &tab.icon);
        set_picture(&card.big_icon, &tab.icon);

        let art = player.map_or("", |p| &p.artwork);
        if card.shown_art.as_deref() != Some(art) {
            card.shown_art = Some(art.to_string());
            set_picture(&card.art, art);
            set_picture(&card.ambient, if art.is_empty() { &tab.icon } else { art });
            if art.is_empty() {
                set_class(&card.root, "no-art", true);
            }
        }
        if card.shown_playing.replace(playing) != Some(playing) {
            card.play.set_inner_html(if playing { icons::PAUSE } else { icons::PLAY });
            card.play.set_title(if playing { "Pause" } else { "Play" });
        }
        let has_next = player.is_some_and(|p| p.can_next);
        card.next.set_disabled(!has_next);
        card.next.set_title(if has_next { "Next" } else { "This site has no next track" });

        if let Some(p) = player.filter(|_| !card.sliding_volume) {
            let v = (p.volume * 100.0).round();
            card.volume.set_value(&v.to_string());
            card.show_volume(v);
        }

        let looping = player.is_some_and(|p| p.looping);
        set_class(&card.repeat, "on", looping);
        set_class(&card.repeat, "hidden", player.is_some_and(|p| p.live)); // a live stream has no end
        set_attribute(&card.repeat, "aria-pressed", if looping { "true" } else { "false" });
        card.repeat.set_title(if looping { "Loop: on (repeats this one)" } else { "Loop: off" });

        let pip = player.is_some_and(|p| p.pip);
        set_class(&card.pip, "hidden", !(pip || player.is_some_and(|p| p.can_pip))); // songs have no picture
        set_class(&card.pip, "on", pip);
        set_attribute(&card.pip, "aria-pressed", if pip { "true" } else { "false" });
        card.pip.set_title(if pip { "Picture in picture: on (click to put it back)" } else { "Picture in picture" });

        self.draw_sound();
        self.draw_progress(now);
    }

    pub fn draw_sound(&mut self) {
        let muted = self.source.muted();
        let silent = muted || self.source.best().is_some_and(|p| p.volume == 0.0);
        let Some(card) = &mut self.card else { return };
        set_class(&card.root, "muted", muted);
        if card.shown_muted.replace(silent) != Some(silent) {
            card.mute.set_inner_html(if silent { icons::MUTED } else { icons::VOLUME });
        }
        card.mute.set_title(if muted { "Unmute tab" } else { "Mute tab" });
    }

    pub fn draw_progress(&mut self, now: f64) {
        let (Some(card), Some(p)) = (&self.card, self.source.best()) else { return };
        let progress = p.progress(now);
        set_class(&card.seek_box, "hidden", progress.is_none());
        set_text(&card.badge, if p.live { "LIVE" } else { "" });
        let Some(part) = progress else { return };
        if !card.sliding_time {
            card.seek.set_value(&(part * 1000.0).to_string());
            card.show_time(part, p.time_at(now));
        }
        set_text(&card.length, &clock(p.duration));
    }
}

/// A cover arrived, or couldn't be loaded: then the site's icon takes its place.
pub fn picture_loaded(e: &Event, ok: bool) {
    let Some(img) = e.target().and_then(|t| t.dyn_into::<HtmlImageElement>().ok()) else { return };
    if !img.class_list().contains("art") {
        return;
    }
    if let Ok(Some(card)) = img.closest(".card") {
        set_class(&card, "no-art", !ok);
    }
    if !ok {
        let _ = img.remove_attribute("src");
    }
}
pub fn animation_ended(e: &Event) {
    let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
    if let (Some(e), Some(t)) = (e.dyn_ref::<AnimationEvent>(), target) {
        if e.animation_name() == "nope" {
            set_class(&t, "nope", false);
        }
    }
}
