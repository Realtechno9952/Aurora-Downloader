//! Turns numbers into the short text yt-dlp prints ("77.00MiB", "18.80MiB/s", "00:03").

pub fn bytes(n: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = n;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{:.0}{}", value, UNITS[0])
    } else {
        format!("{:.2}{}", value, UNITS[unit])
    }
}

pub fn speed(bytes_per_second: f64) -> String {
    format!("{}/s", bytes(bytes_per_second))
}

pub fn duration(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_look_like_ytdlp() {
        assert_eq!(bytes(512.0), "512B");
        assert_eq!(bytes(1536.0), "1.50KiB");
        assert_eq!(bytes(80.0 * 1024.0 * 1024.0), "80.00MiB");
        assert_eq!(speed(2.0 * 1024.0 * 1024.0), "2.00MiB/s");
    }

    #[test]
    fn times_look_like_ytdlp() {
        assert_eq!(duration(3), "00:03");
        assert_eq!(duration(75), "01:15");
        assert_eq!(duration(3725), "01:02:05");
    }
}
