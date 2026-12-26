//! A [`Player`] on its way from a page to the panel, as a message.

use crate::object::{flag, get, make, number, set, text};
use glass_sound_core::sound::Player;
use wasm_bindgen::prelude::*;

/// The message for a player. Its picture is left out when the panel has it already (pictures
/// can be large).
pub fn write(p: &Player, with_artwork: bool) -> JsValue {
    let o = make(&[
        ("paused", p.paused.into()),
        ("time", p.time.into()),
        ("duration", p.duration.into()),
        ("live", p.live.into()),
        ("rate", p.rate.into()),
        ("volume", p.volume.into()),
        ("muted", p.muted.into()),
        ("loop", p.looping.into()),
        ("title", p.title.as_str().into()),
        ("artist", p.artist.as_str().into()),
        ("canNext", p.can_next.into()),
        ("canPip", p.can_pip.into()),
        ("pip", p.pip.into()),
        ("at", p.at.into()),
    ]);
    if with_artwork {
        set(&o, "artwork", p.artwork.as_str());
    }
    o
}

/// Reads such a message. Without a picture in it, `before` says what the picture was.
pub fn read(o: &JsValue, before: Option<&Player>) -> Player {
    let artwork = get(o, "artwork").as_string().or_else(|| before.map(|p| p.artwork.clone())).unwrap_or_default();
    Player {
        paused: flag(o, "paused"),
        time: number(o, "time").unwrap_or(0.0),
        duration: number(o, "duration").unwrap_or(0.0),
        live: flag(o, "live"),
        rate: number(o, "rate").filter(|r| *r > 0.0).unwrap_or(1.0),
        volume: number(o, "volume").unwrap_or(1.0),
        muted: flag(o, "muted"),
        looping: flag(o, "loop"),
        title: text(o, "title"),
        artist: text(o, "artist"),
        artwork,
        can_next: flag(o, "canNext"),
        can_pip: flag(o, "canPip"),
        pip: flag(o, "pip"),
        at: number(o, "at").unwrap_or(0.0),
    }
}
