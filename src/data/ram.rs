use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;

/// Detailed memory and swap snapshot read once from `/proc/meminfo`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RamDetails {
    pub total_kib: u64,
    pub available_kib: u64,
    pub used_kib: u64,
    pub cached_kib: u64,
    pub buffers_kib: u64,
    pub swap_total_kib: u64,
    pub swap_used_kib: u64,
}

impl RamDetails {
    pub fn percent(&self) -> f32 {
        if self.total_kib == 0 {
            return 0.0;
        }
        (self.used_kib as f32 / self.total_kib as f32 * 100.0).clamp(0.0, 100.0)
    }

    pub fn cache_percent(&self) -> f32 {
        if self.total_kib == 0 {
            return 0.0;
        }
        (self.cached_kib as f32 / self.total_kib as f32 * 100.0).clamp(0.0, 100.0)
    }

    pub fn swap_percent(&self) -> f32 {
        if self.swap_total_kib == 0 {
            return 0.0;
        }
        (self.swap_used_kib as f32 / self.swap_total_kib as f32 * 100.0).clamp(0.0, 100.0)
    }
}

/// Formats KiB as `X.X GiB` (when >= 1 GiB) or `XXX MiB` without allocating.
pub fn fmt_kib_into(kib: u64, out: &mut String) {
    if kib >= 1024 * 1024 {
        let gib = kib as f32 / (1024.0 * 1024.0);
        let _ = write!(out, "{gib:.1} GiB");
    } else {
        let mib = (kib as f32 / 1024.0).round() as u64;
        let _ = write!(out, "{mib} MiB");
    }
}

fn parse_value(line: &str) -> Option<u64> {
    line.split_whitespace().nth(1)?.parse().ok()
}

fn parse_meminfo_pair(data: &str) -> (Option<u64>, Option<u64>) {
    let mut total = None;
    let mut available = None;
    for line in data.lines() {
        if total.is_none() && line.starts_with("MemTotal:") {
            total = parse_value(line);
        } else if available.is_none() && line.starts_with("MemAvailable:") {
            available = parse_value(line);
        }
        if total.is_some() && available.is_some() {
            break;
        }
    }
    (total, available)
}

fn parse_meminfo_details(data: &str) -> RamDetails {
    let mut total = None;
    let mut available = None;
    let mut cached = 0u64;
    let mut reclaimable = 0u64;
    let mut buffers = 0u64;
    let mut swap_total = None;
    let mut swap_free = None;
    let mut got_cached = false;
    let mut got_reclaim = false;
    let mut got_buffers = false;

    for line in data.lines() {
        if total.is_none() && line.starts_with("MemTotal:") {
            total = parse_value(line);
        } else if available.is_none() && line.starts_with("MemAvailable:") {
            available = parse_value(line);
        } else if !got_buffers && line.starts_with("Buffers:") {
            buffers = parse_value(line).unwrap_or(0);
            got_buffers = true;
        } else if !got_cached && line.starts_with("Cached:") {
            cached = parse_value(line).unwrap_or(0);
            got_cached = true;
        } else if !got_reclaim && line.starts_with("SReclaimable:") {
            reclaimable = parse_value(line).unwrap_or(0);
            got_reclaim = true;
        } else if swap_total.is_none() && line.starts_with("SwapTotal:") {
            swap_total = parse_value(line);
        } else if swap_free.is_none() && line.starts_with("SwapFree:") {
            swap_free = parse_value(line);
        }
        if total.is_some()
            && available.is_some()
            && got_buffers
            && got_cached
            && got_reclaim
            && swap_total.is_some()
            && swap_free.is_some()
        {
            break;
        }
    }

    let total_kib = total.unwrap_or(0);
    let available_kib = available.unwrap_or(0);
    let swap_total_kib = swap_total.unwrap_or(0);
    let swap_free_kib = swap_free.unwrap_or(swap_total_kib);

    RamDetails {
        total_kib,
        available_kib,
        used_kib: total_kib.saturating_sub(available_kib),
        cached_kib: cached.saturating_add(reclaimable),
        buffers_kib: buffers,
        swap_total_kib,
        swap_used_kib: swap_total_kib.saturating_sub(swap_free_kib),
    }
}

fn read_meminfo_pair() -> (u64, u64) {
    let mut buf = [0u8; 512];
    if let Ok(n) = File::open("/proc/meminfo").and_then(|mut f| f.read(&mut buf)) {
        let usable = if n == buf.len() {
            buf[..n]
                .iter()
                .rposition(|&b| b == b'\n')
                .map(|i| &buf[..=i])
                .unwrap_or(&[])
        } else {
            &buf[..n]
        };
        if let Ok(data) = std::str::from_utf8(usable) {
            if let (Some(total), Some(available)) = parse_meminfo_pair(data) {
                return (total, available);
            }
        }
    }
    let data = std::fs::read_to_string("/proc/meminfo").unwrap();
    let (total, available) = parse_meminfo_pair(&data);
    (total.unwrap(), available.unwrap())
}

pub fn ram_details() -> RamDetails {
    let mut buf = [0u8; 2048];
    if let Ok(n) = File::open("/proc/meminfo").and_then(|mut f| f.read(&mut buf)) {
        let usable = if n == buf.len() {
            buf[..n]
                .iter()
                .rposition(|&b| b == b'\n')
                .map(|i| &buf[..=i])
                .unwrap_or(&[])
        } else {
            &buf[..n]
        };
        if let Ok(data) = std::str::from_utf8(usable) {
            let details = parse_meminfo_details(data);
            if details.total_kib > 0 && details.swap_total_kib > 0 {
                return details;
            }
        }
    }
    let data = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    parse_meminfo_details(&data)
}

#[cfg(all(test, target_os = "linux"))]
fn meminfo(key: &str) -> u64 {
    let (total, available) = read_meminfo_pair();
    match key {
        "MemTotal:" => total,
        "MemAvailable:" => available,
        _ => {
            let data = std::fs::read_to_string("/proc/meminfo").unwrap();
            let line = data.lines().find(|l| l.starts_with(key)).unwrap();
            parse_value(line).unwrap()
        }
    }
}

pub fn ram_percent() -> f32 {
    let (total, available) = read_meminfo_pair();
    if total == 0 {
        return 0.0;
    }
    let used = total.saturating_sub(available);

    used as f32 / total as f32 * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_meminfo_details_and_formats_units() {
        let sample = "\
MemTotal:       16384000 kB
MemFree:         2000000 kB
MemAvailable:    6553600 kB
Buffers:          327680 kB
Cached:          2097152 kB
SwapTotal:       4194304 kB
SwapFree:        3145728 kB
SReclaimable:     524288 kB
";
        let d = parse_meminfo_details(sample);
        assert_eq!(d.total_kib, 16_384_000);
        assert_eq!(d.available_kib, 6_553_600);
        assert_eq!(d.used_kib, 9_830_400);
        assert_eq!(d.cached_kib, 2_621_440);
        assert_eq!(d.buffers_kib, 327_680);
        assert_eq!(d.swap_total_kib, 4_194_304);
        assert_eq!(d.swap_used_kib, 1_048_576);
        assert!((d.percent() - 60.0).abs() < 0.01);
        assert!((d.swap_percent() - 25.0).abs() < 0.01);

        let mut buf = String::new();
        fmt_kib_into(2_621_440, &mut buf);
        assert_eq!(buf, "2.5 GiB");
        buf.clear();
        fmt_kib_into(327_680, &mut buf);
        assert_eq!(buf, "320 MiB");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn meminfo_reads_total_and_available() {
        let total = meminfo("MemTotal:");
        let available = meminfo("MemAvailable:");
        assert!(total > 0);
        assert!(available <= total);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn ram_percent_in_valid_range() {
        let pct = ram_percent();
        assert!((0.0..=100.0).contains(&pct));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn ram_details_reads_valid_snapshot() {
        let d = ram_details();
        assert!(d.total_kib > 0);
        assert!(d.available_kib <= d.total_kib);
        assert!((0.0..=100.0).contains(&d.percent()));
    }
}
