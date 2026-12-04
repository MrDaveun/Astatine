fn meminfo(key: &str) -> u64 {
    let data = std::fs::read_to_string("/proc/meminfo").unwrap();
    let line = data.lines().find(|l| l.starts_with(key)).unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

pub fn ram_percent() -> f32 {
    let total = meminfo("MemTotal:");
    let available = meminfo("MemAvailable:");
    let used = total - available;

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
