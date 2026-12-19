pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub position: u64,
    pub length: u64,
}

/// Fetches the active MPRIS track and optionally its `mpris:artUrl` using a
/// single D-Bus connection and metadata query.
pub fn current_track_and_art(want_art: bool) -> (Option<Track>, Option<String>) {
    let Some(player) = active_player() else {
        return (None, None);
    };
    let Ok(metadata) = player.get_metadata() else {
        return (None, None);
    };
    let Ok(status) = player.get_playback_status() else {
        return (None, None);
    };

    let art_url = if want_art {
        metadata
            .art_url()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    } else {
        None
    };

    let track = Track {
        title: metadata.title().unwrap_or("No Title").to_string(),
        artist: metadata.artists().map(|a| a.join(", ")).unwrap_or_default(),
        playing: matches!(status, mpris::PlaybackStatus::Playing),
        position: player.get_position().map(|d| d.as_secs()).unwrap_or(0),
        length: metadata.length().map(|d| d.as_secs()).unwrap_or(0),
    };
    (Some(track), art_url)
}

#[allow(dead_code)]
pub fn current_track() -> Option<Track> {
    current_track_and_art(false).0
}

fn active_player() -> Option<mpris::Player> {
    let finder = mpris::PlayerFinder::new().ok()?;
    finder.find_active().ok()
}

pub fn play_pause() {
    if let Some(player) = active_player() {
        let _ = player.play_pause();
    }
}

pub fn next() {
    if let Some(player) = active_player() {
        let _ = player.next();
    }
}

pub fn previous() {
    if let Some(player) = active_player() {
        let _ = player.previous();
    }
}

pub fn fmt_time(seconds: u64) -> String {
    let minutes = seconds / 60;
    let rest = seconds % 60;

    format!("{}:{:02}", minutes, rest)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn truncate(text: &str, max: usize) -> String {
    let mut iter = text.char_indices();
    let keep = max.saturating_sub(1);
    if let Some((idx, _)) = iter.nth(keep) {
        if iter.next().is_some() || max == 0 {
            let mut out = String::with_capacity(idx + '…'.len_utf8());
            out.push_str(&text[..idx]);
            out.push('…');
            return out;
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_time_formats_minutes_and_seconds() {
        assert_eq!(fmt_time(0), "0:00");
        assert_eq!(fmt_time(5), "0:05");
        assert_eq!(fmt_time(59), "0:59");
        assert_eq!(fmt_time(60), "1:00");
        assert_eq!(fmt_time(125), "2:05");
        assert_eq!(fmt_time(3661), "61:01");
    }

    #[test]
    fn truncate_keeps_short_and_exact_text() {
        assert_eq!(truncate("", 3), "");
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abc", 3), "abc");
    }

    #[test]
    fn truncate_cuts_long_text_with_ellipsis() {
        assert_eq!(truncate("Astatine", 5), "Asta…");
        assert_eq!(truncate("Astatine", 1), "…");
        assert_eq!(truncate("Astatine", 0), "…");
    }

    #[test]
    fn truncate_handles_unicode() {
        assert_eq!(truncate("café music", 6), "café …");
    }
}
