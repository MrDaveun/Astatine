use std::fs::File;
use std::io::Read;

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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn meminfo_reads_total_and_available() {
        let total = meminfo("MemTotal:");
        let available = meminfo("MemAvailable:");
        assert!(total > 0);
        assert!(available <= total);
    }

    #[test]
    fn ram_percent_in_valid_range() {
        let pct = ram_percent();
        assert!((0.0..=100.0).contains(&pct));
    }
}
