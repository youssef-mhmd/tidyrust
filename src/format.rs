//! Sizes and ages as people read them.
use std::time::SystemTime;

pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // 1023.95 would print as "1024.0", so move up a unit just before that.
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// How long ago `then` was. Times in the future count as today.
pub fn age(then: Option<SystemTime>, now: SystemTime) -> String {
    let Some(then) = then else { return "-".into() };
    match now.duration_since(then).map_or(0, |d| d.as_secs() / 86_400) {
        0 => "today".into(),
        1 => "1 day ago".into(),
        days => format!("{days} days ago"),
    }
}

/// Shortens text to `width` characters. The end stays, as that is where paths differ.
pub fn keep_end(text: &str, width: usize) -> String {
    let extra = text.chars().count().saturating_sub(width);
    if extra == 0 {
        return text.to_string();
    }
    std::iter::once('…')
        .chain(text.chars().skip(extra + 1))
        .take(width)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sizes() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KB"),
            (1024 * 1024 - 1, "1.0 MB"),
            (219_902_325_555, "204.8 GB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn long_text_keeps_its_end() {
        assert_eq!(keep_end("abc", 3), "abc");
        assert_eq!(keep_end("abcdé", 3), "…dé");
        assert_eq!(keep_end("abc", 1), "…");
        assert_eq!(keep_end("abc", 0), "");
    }

    #[test]
    fn ages() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10 * 86_400);
        let days = |n: u64| Some(now - Duration::from_secs(n * 86_400));
        assert_eq!(age(None, now), "-");
        assert_eq!(age(days(0), now), "today");
        assert_eq!(age(days(1), now), "1 day ago");
        assert_eq!(age(days(9), now), "9 days ago");
        assert_eq!(age(Some(now + Duration::from_secs(99_999)), now), "today");
    }
}
