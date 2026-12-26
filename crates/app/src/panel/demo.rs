//! Sample cards, for looking at the design with `panel.html` opened outside the browser's
//! extensions.

use super::Item;
use glass_sound_core::sound::{Player, Source};
use glass_sound_web::chrome::Tab;
use std::collections::BTreeMap;

fn art(from: &str, to: &str) -> String {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{from}"/><stop offset="1" stop-color="{to}"/></linearGradient></defs><rect width="160" height="90" fill="url(#g)"/><circle cx="118" cy="30" r="26" fill="#fff" opacity=".18"/></svg>"##
    );
    format!("data:image/svg+xml,{}", js_sys::encode_uri_component(&svg))
}

pub fn items(now: f64) -> BTreeMap<i32, Item> {
    let video = Player { paused: false, volume: 0.8, at: now, ..Default::default() };
    let sites = [
        ("YouTube", "https://www.youtube.com/watch?v=demo", Some(Player {
            title: "Night drive: synthwave mix for focus".into(),
            artist: "Neon Waves".into(),
            can_next: true,
            can_pip: true,
            time: 754.0,
            duration: 3420.0,
            artwork: art("#7c3aed", "#0b0814"),
            ..video.clone()
        })),
        ("Spotify", "https://open.spotify.com/", Some(Player {
            paused: true,
            title: "Violet Hour".into(),
            artist: "Studio Session".into(),
            looping: true,
            time: 96.0,
            duration: 245.0,
            volume: 0.45,
            artwork: art("#a855f7", "#1e0b3a"),
            ..video.clone()
        })),
        ("Twitch", "https://www.twitch.tv/demo", Some(Player {
            title: "Building a browser extension live".into(),
            live: true,
            volume: 0.6,
            can_pip: true,
            pip: true,
            ..video
        })),
        ("Browser game", "https://game.example.com/", None),
    ];
    let item = |(i, (title, url, player)): (usize, (&str, &str, Option<Player>))| {
        let source = Source {
            audible: player.as_ref().is_none_or(|p| !p.paused),
            active: now - i as f64 * 1000.0,
            frames: player.map(|p| (0, p)).into_iter().collect(),
            ..Default::default()
        };
        let id = i as i32 + 1;
        (id, Item { tab: Tab { id, title: title.into(), url: url.into(), ..Default::default() }, source, card: None })
    };
    sites.into_iter().enumerate().map(item).collect()
}
