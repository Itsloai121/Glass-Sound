//! The thinking behind Glass Sound, with no browser in it, so all of it can be tested with
//! a plain `cargo test`.

pub mod art;
pub mod place;
pub mod sound;
pub mod wave;

/// Keeps `v` between `low` and `high`. When there is no room (`high` below `low`), `low` wins.
pub fn clamp(v: f64, low: f64, high: f64) -> f64 {
    v.max(low).min(high.max(low))
}
