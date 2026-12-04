pub fn cpu_use() -> (u64, u64) {
    let data = std::fs::read_to_string("/proc/stat").unwrap();
    let line = data.lines().next().unwrap();
    let numbers: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .map(|n| n.parse().unwrap())
        .collect();
    let idle: u64 = numbers[3] + numbers[4];
    let total: u64 = numbers[..8].iter().sum();
    (total, idle)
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
}

impl CpuSampler {
    pub fn new() -> Self {
        Self { prev: cpu_use() }
    }

    pub fn sample(&mut self) -> f32 {
        let curr = cpu_use();
        let usage = percent(self.prev, curr);
        self.prev = curr;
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
}
