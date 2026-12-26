//! Which picture belongs to a video or song.

/// The id in a YouTube address: its host, path, and `v` parameter.
pub fn youtube_id<'a>(host: &str, path: &'a str, v: Option<&'a str>) -> Option<&'a str> {
    if host == "youtu.be" {
        return path.strip_prefix('/').filter(|id| !id.is_empty());
    }
    let ours = |site: &str| host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'));
    if !ours("youtube.com") && !ours("youtube-nocookie.com") {
        return None;
    }
    if let Some(v) = v.filter(|v| !v.is_empty()) {
        return Some(v);
    }
    let mut parts = path.split('/').skip_while(|p| !matches!(*p, "embed" | "shorts" | "live"));
    parts.next()?;
    let id = parts.next()?;
    let end = id.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(id.len());
    (end >= 6).then(|| &id[..end])
}

/// How many pixels a size like "512x512" or "96x96 48x48" promises (its first one counts).
pub fn pixels(sizes: &str) -> u64 {
    let first = sizes.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let mut sides = first.split('x').map(|n| n.parse::<u64>().unwrap_or(0));
    sides.next().unwrap_or(0).saturating_mul(sides.next().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_ids_are_found_in_every_kind_of_address() {
        let id = Some("jNQXAC9IVRw");
        assert_eq!(youtube_id("www.youtube.com", "/watch", id), id);
        assert_eq!(youtube_id("youtube.com", "/shorts/jNQXAC9IVRw", None), id);
        assert_eq!(youtube_id("www.youtube-nocookie.com", "/embed/jNQXAC9IVRw", None), id);
        assert_eq!(youtube_id("m.youtube.com", "/live/jNQXAC9IVRw?x", None), id);
        assert_eq!(youtube_id("youtu.be", "/jNQXAC9IVRw", None), id);
    }

    #[test]
    fn other_addresses_have_none() {
        assert_eq!(youtube_id("notyoutube.com", "/watch", Some("jNQXAC9IVRw")), None);
        assert_eq!(youtube_id("youtube.com.evil.example", "/watch", Some("jNQXAC9IVRw")), None);
        assert_eq!(youtube_id("www.youtube.com", "/feed/library", None), None);
        assert_eq!(youtube_id("www.youtube.com", "/shorts/abc", None), None);
        assert_eq!(youtube_id("youtu.be", "/", None), None);
    }

    #[test]
    fn the_biggest_picture_is_known_by_its_size() {
        assert_eq!(pixels("512x512"), 262_144);
        assert_eq!(pixels("96X96 48x48"), 9_216);
        assert_eq!(pixels("any"), 0);
        assert_eq!(pixels(""), 0);
    }
}
