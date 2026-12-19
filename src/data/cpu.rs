use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;

/// Detailed CPU snapshot populated only when the expanded metrics card is open.
#[derive(Debug, Clone, Default)]
pub struct CpuDetails {
    pub total_percent: f32,
    pub cores: Vec<f32>,
    pub load_avg: [f32; 3],
    pub freq_ghz: Option<f32>,
    pub temp_c: Option<f32>,
}

pub fn cpu_use() -> (u64, u64) {
    let mut buf = [0u8; 256];
    let n = File::open("/proc/stat")
        .and_then(|mut f| f.read(&mut buf))
        .unwrap_or(0);
    if let Some(end) = buf[..n].iter().position(|&b| b == b'\n') {
        if let Ok(line) = std::str::from_utf8(&buf[..end]) {
            return parse_cpu_line(line);
        }
    }
    let data = std::fs::read_to_string("/proc/stat").unwrap();
    let line = data.lines().next().unwrap();
    parse_cpu_line(line)
}

fn parse_cpu_line(line: &str) -> (u64, u64) {
    let mut total = 0u64;
    let mut idle = 0u64;
    for (i, tok) in line.split_whitespace().skip(1).take(8).enumerate() {
        let val: u64 = tok.parse().unwrap_or(0);
        total += val;
        if i == 3 || i == 4 {
            idle += val;
        }
    }
    (total, idle)
}

fn is_core_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("cpu") else {
        return false;
    };
    let mut chars = rest.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_digit() {
        return false;
    }
    for ch in chars {
        if ch.is_ascii_whitespace() {
            return true;
        }
        if !ch.is_ascii_digit() {
            return false;
        }
    }
    false
}

fn parse_load_avg(data: &str) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (i, tok) in data.split_whitespace().take(3).enumerate() {
        out[i] = tok.parse::<f32>().unwrap_or(0.0);
    }
    out
}

fn read_load_avg() -> [f32; 3] {
    let mut buf = [0u8; 64];
    let n = File::open("/proc/loadavg")
        .and_then(|mut f| f.read(&mut buf))
        .unwrap_or(0);
    if n > 0 {
        if let Ok(text) = std::str::from_utf8(&buf[..n]) {
            return parse_load_avg(text);
        }
    }
    [0.0; 3]
}

fn read_freq_ghz() -> Option<f32> {
    let mut buf = [0u8; 32];
    if let Ok(n) = File::open("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        .and_then(|mut f| f.read(&mut buf))
    {
        if let Ok(s) = std::str::from_utf8(&buf[..n]) {
            if let Ok(khz) = s.trim().parse::<f32>() {
                if khz > 0.0 {
                    return Some(khz / 1_000_000.0);
                }
            }
        }
    }
    // Fallback: first `cpu MHz` line in /proc/cpuinfo (small prefix read avoids full scan).
    let mut info_buf = [0u8; 1024];
    if let Ok(n) = File::open("/proc/cpuinfo").and_then(|mut f| f.read(&mut info_buf)) {
        if let Ok(text) = std::str::from_utf8(&info_buf[..n]) {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("cpu MHz") {
                    if let Some((_, val)) = rest.split_once(':') {
                        if let Ok(mhz) = val.trim().parse::<f32>() {
                            if mhz > 0.0 {
                                return Some(mhz / 1000.0);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn find_temp_path() -> Option<PathBuf> {
    // Prefer dedicated CPU hwmon sensors (Intel coretemp, AMD k10temp/zenpower, ARM cpu_thermal).
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let dir = entry.path();
            let name = fs::read_to_string(dir.join("name"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "soc_thermal" | "acpitz"
            ) {
                let candidate = dir.join("temp1_input");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    // Fallback: thermal zone labeled for CPU/x86 package temperature.
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        let mut fallback = None;
        for entry in entries.flatten() {
            let dir = entry.path();
            let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.starts_with("thermal_zone") {
                continue;
            }
            let ztype = fs::read_to_string(dir.join("type"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let temp = dir.join("temp");
            if !temp.exists() {
                continue;
            }
            if ztype.contains("cpu") || ztype.contains("pkg") || ztype.contains("tctl") {
                return Some(temp);
            }
            if fallback.is_none() {
                fallback = Some(temp);
            }
        }
        return fallback;
    }
    None
}

fn read_temp_c(path: &std::path::Path) -> Option<f32> {
    let mut buf = [0u8; 32];
    let n = File::open(path).and_then(|mut f| f.read(&mut buf)).ok()?;
    let s = std::str::from_utf8(&buf[..n]).ok()?;
    let raw = s.trim().parse::<f32>().ok()?;
    let celsius = if raw > 200.0 { raw / 1000.0 } else { raw };
    if (0.0..=150.0).contains(&celsius) {
        Some(celsius)
    } else {
        None
    }
}

pub fn percent(prev: (u64, u64), curr: (u64, u64)) -> f32 {
    let delta_total = curr.0.saturating_sub(prev.0);
    let delta_idle = curr.1.saturating_sub(prev.1);
    if delta_total == 0 {
        return 0.0;
    }
    delta_total.saturating_sub(delta_idle) as f32 / delta_total as f32 * 100.0
}

pub struct CpuSampler {
    prev: (u64, u64),
    prev_cores: Vec<(u64, u64)>,
    temp_path: Option<PathBuf>,
    temp_searched: bool,
}

impl CpuSampler {
    pub fn new() -> Self {
        Self {
            prev: cpu_use(),
            prev_cores: Vec::new(),
            temp_path: None,
            temp_searched: false,
        }
    }

    pub fn sample(&mut self) -> f32 {
        let curr = cpu_use();
        let usage = percent(self.prev, curr);
        self.prev = curr;
        usage
    }

    /// Reads full `/proc/stat` once to update both total and per-core utilization,
    /// plus load average, frequency, and optional cached CPU temperature.
    pub fn sample_details(&mut self, out: &mut CpuDetails) -> f32 {
        let data = fs::read_to_string("/proc/stat").unwrap_or_default();
        let mut total_curr = self.prev;
        let mut core_idx = 0usize;
        let had_prev_cores = !self.prev_cores.is_empty();
        out.cores.clear();

        for line in data.lines() {
            if line.starts_with("cpu ") {
                total_curr = parse_cpu_line(line);
            } else if is_core_line(line) {
                let curr = parse_cpu_line(line);
                let pct = if had_prev_cores {
                    if let Some(&prev) = self.prev_cores.get(core_idx) {
                        percent(prev, curr)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                out.cores.push(pct.clamp(0.0, 100.0));
                if core_idx < self.prev_cores.len() {
                    self.prev_cores[core_idx] = curr;
                } else {
                    self.prev_cores.push(curr);
                }
                core_idx += 1;
            } else if core_idx > 0 {
                break;
            }
        }
        self.prev_cores.truncate(core_idx);

        let usage = percent(self.prev, total_curr).clamp(0.0, 100.0);
        self.prev = total_curr;
        out.total_percent = usage;
        out.load_avg = read_load_avg();
        out.freq_ghz = read_freq_ghz();
        if !self.temp_searched {
            self.temp_path = find_temp_path();
            self.temp_searched = true;
        }
        out.temp_c = self.temp_path.as_deref().and_then(read_temp_c);
        usage
    }
}

impl Default for CpuSampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_zero_delta() {
        assert_eq!(percent((100, 50), (100, 50)), 0.0);
    }

    #[test]
    fn percent_full_usage() {
        assert_eq!(percent((100, 50), (200, 50)), 100.0);
    }

    #[test]
    fn percent_all_idle() {
        assert_eq!(percent((100, 50), (200, 150)), 0.0);
    }

    #[test]
    fn percent_half_usage() {
        let usage = percent((100, 50), (200, 100));
        assert!((usage - 50.0).abs() < f32::EPSILON);
    }

    #[test]
    fn percent_saturates_on_underflow() {
        assert_eq!(percent((200, 100), (100, 50)), 0.0);
        assert_eq!(percent((100, 50), (110, 100)), 0.0);
    }

    #[test]
    fn parses_core_lines_and_load_avg() {
        assert!(is_core_line("cpu0 12 0 4 100 2 0 0 0"));
        assert!(is_core_line("cpu15 12 0 4 100 2 0 0 0"));
        assert!(!is_core_line("cpu 12 0 4 100 2 0 0 0"));
        assert!(!is_core_line("ctxt 12345"));

        let load = parse_load_avg("1.24 0.98 0.72 2/512 9876");
        assert!((load[0] - 1.24).abs() < 1e-4);
        assert!((load[1] - 0.98).abs() < 1e-4);
        assert!((load[2] - 0.72).abs() < 1e-4);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn cpu_use_reads_proc_stat() {
        let (total, idle) = cpu_use();
        assert!(total > 0);
        assert!(total >= idle);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn sampler_returns_valid_percentage() {
        let mut sampler = CpuSampler::default();
        let usage = sampler.sample();
        assert!((0.0..=100.0).contains(&usage));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn sampler_details_reads_cores() {
        let mut sampler = CpuSampler::default();
        let mut details = CpuDetails::default();
        let usage = sampler.sample_details(&mut details);
        assert!((0.0..=100.0).contains(&usage));
        assert!(!details.cores.is_empty());
    }
}
