//! What is playing: one [`Source`] per browser tab, with a [`Player`] for every frame of the
//! page that has a video or a song in it.

use std::collections::BTreeMap;

/// One video or song, as the page last described it.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub paused: bool,
    /// Seconds into it, at the moment `at`.
    pub time: f64,
    /// Seconds; 0 when the page doesn't know.
    pub duration: f64,
    pub live: bool,
    pub rate: f64,
    pub volume: f64,
    pub muted: bool,
    pub looping: bool,
    pub title: String,
    pub artist: String,
    pub artwork: String,
    pub can_next: bool,
    pub can_pip: bool,
    pub pip: bool,
    /// When this was true (milliseconds, like `Date.now()`).
    pub at: f64,
}

impl Default for Player {
    fn default() -> Self {
        Player {
            paused: true,
            time: 0.0,
            duration: 0.0,
            live: false,
            rate: 1.0,
            volume: 1.0,
            muted: false,
            looping: false,
            title: String::new(),
            artist: String::new(),
            artwork: String::new(),
            can_next: false,
            can_pip: false,
            pip: false,
            at: 0.0,
        }
    }
}

impl Player {
    /// Where it is now. Pages only report now and then, so this counts on from the last report.
    pub fn time_at(&self, now: f64) -> f64 {
        let played = if self.paused { 0.0 } else { (now - self.at) / 1000.0 * self.rate };
        let t = self.time + played;
        if self.duration > 0.0 { t.min(self.duration) } else { t }
    }

    /// Makes `t` the known position at `now`.
    pub fn move_to(&mut self, t: f64, now: f64) {
        self.time = t.max(0.0);
        self.at = now;
    }

    /// Plays or pauses, keeping the position it had reached.
    pub fn set_paused(&mut self, paused: bool, now: f64) {
        self.move_to(self.time_at(now), now);
        self.paused = paused;
    }

    /// How far through it is, 0 to 1. None for a live stream or an unknown length.
    pub fn progress(&self, now: f64) -> Option<f64> {
        (!self.live && self.duration > 0.0).then(|| self.time_at(now) / self.duration)
    }
}

/// A browser tab that makes sound, or has something that can.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    /// The browser hears sound from this tab.
    pub audible: bool,
    /// The tab is muted in the browser (its players may be muted too).
    pub tab_muted: bool,
    pub frames: BTreeMap<i32, Player>,
    /// When it last started playing, for the order of the list.
    pub active: f64,
}

impl Source {
    /// The player to show: one that is playing, else the one heard from last.
    pub fn best_frame(&self) -> Option<i32> {
        let mut best: Option<(i32, &Player)> = None;
        for (id, p) in &self.frames {
            let better = best.is_none_or(|(_, b)| match (p.paused, b.paused) {
                (false, true) => true,
                (true, false) => false,
                _ => p.at > b.at,
            });
            if better {
                best = Some((*id, p));
            }
        }
        best.map(|(id, _)| id)
    }
    pub fn best(&self) -> Option<&Player> {
        self.frames.get(&self.best_frame()?)
    }
    pub fn best_mut(&mut self) -> Option<&mut Player> {
        let id = self.best_frame()?;
        self.frames.get_mut(&id)
    }
    pub fn visible(&self) -> bool {
        self.audible || !self.frames.is_empty()
    }
    pub fn playing(&self) -> bool {
        self.best().map_or(self.audible, |p| !p.paused)
    }
    pub fn muted(&self) -> bool {
        self.tab_muted || self.best().is_some_and(|p| p.muted)
    }
}

/// The tabs to show, in order: playing ones first, then the most recently active.
pub fn in_order(sources: &BTreeMap<i32, Source>) -> Vec<i32> {
    let mut shown: Vec<_> = sources.iter().filter(|(_, s)| s.visible()).collect();
    shown.sort_by(|(_, a), (_, b)| b.playing().cmp(&a.playing()).then(b.active.total_cmp(&a.active)));
    shown.into_iter().map(|(id, _)| *id).collect()
}

/// The line under the title.
pub fn summary(playing: usize, total: usize) -> String {
    match total {
        0 => "Nothing playing".into(),
        1 => format!("{playing} playing · 1 source"),
        n => format!("{playing} playing · {n} sources"),
    }
}

/// Seconds as a clock: 0:07, 12:34, 1:02:03.
pub fn clock(seconds: f64) -> String {
    let t = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (t / 3600, t % 3600 / 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(at: f64) -> Player {
        Player { paused: false, at, ..Default::default() }
    }
    fn paused(at: f64) -> Player {
        Player { at, ..Default::default() }
    }
    fn tab(frames: Vec<Player>) -> Source {
        Source { frames: frames.into_iter().enumerate().map(|(i, p)| (i as i32, p)).collect(), ..Default::default() }
    }

    #[test]
    fn the_position_counts_on_between_reports() {
        let mut p = Player { time: 10.0, duration: 60.0, rate: 2.0, ..playing(1_000.0) };
        assert_eq!(p.time_at(6_000.0), 20.0);
        assert_eq!(p.time_at(99_000.0), 60.0, "never past the end");
        p.set_paused(true, 6_000.0);
        assert_eq!(p.time_at(50_000.0), 20.0, "paused where it was");
        p.move_to(-5.0, 0.0);
        assert_eq!(p.time, 0.0);
    }

    #[test]
    fn progress_is_only_known_with_a_length() {
        let p = Player { time: 15.0, duration: 60.0, ..paused(0.0) };
        assert_eq!(p.progress(0.0), Some(0.25));
        assert_eq!(Player { live: true, ..p.clone() }.progress(0.0), None);
        assert_eq!(Player { duration: 0.0, ..p }.progress(0.0), None);
    }

    #[test]
    fn a_playing_frame_beats_a_paused_one_then_the_newest_wins() {
        assert_eq!(tab(vec![paused(9.0), playing(1.0)]).best_frame(), Some(1));
        assert_eq!(tab(vec![playing(1.0), paused(9.0)]).best_frame(), Some(0));
        assert_eq!(tab(vec![playing(1.0), playing(2.0)]).best_frame(), Some(1));
        assert_eq!(tab(vec![]).best_frame(), None);
    }

    #[test]
    fn a_tab_without_players_counts_as_playing_while_it_is_heard() {
        let game = Source { audible: true, ..Default::default() };
        assert!(game.visible() && game.playing() && !game.muted());
        assert!(!Source::default().visible());
        assert!(!Source { audible: true, ..tab(vec![paused(0.0)]) }.playing());
    }

    #[test]
    fn muted_means_the_tab_or_its_player() {
        assert!(Source { tab_muted: true, ..Default::default() }.muted());
        assert!(tab(vec![Player { muted: true, ..playing(0.0) }]).muted());
    }

    #[test]
    fn playing_tabs_come_first_then_the_latest() {
        let sources = BTreeMap::from([
            (1, Source { active: 50.0, ..tab(vec![paused(0.0)]) }),
            (2, Source { active: 10.0, ..tab(vec![playing(0.0)]) }),
            (3, Source { active: 20.0, ..tab(vec![playing(0.0)]) }),
            (4, Source::default()),
        ]);
        assert_eq!(in_order(&sources), [3, 2, 1]);
    }

    #[test]
    fn words_and_clocks() {
        assert_eq!(summary(0, 0), "Nothing playing");
        assert_eq!(summary(1, 1), "1 playing · 1 source");
        assert_eq!(summary(1, 3), "1 playing · 3 sources");
        for (t, text) in [(0.0, "0:00"), (7.9, "0:07"), (754.0, "12:34"), (3723.0, "1:02:03"), (-4.0, "0:00"), (f64::INFINITY, "0:00")] {
            assert_eq!(clock(t), text);
        }
    }
}
