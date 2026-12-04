pub fn clock_time() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_time_uses_hh_mm_format() {
        let time = clock_time();
        assert_eq!(time.len(), 5);

        let (hour, minute) = time.split_once(':').expect("expected HH:MM format");
        assert_eq!(hour.len(), 2);
        assert_eq!(minute.len(), 2);
        assert!(hour.parse::<u32>().unwrap() < 24);
        assert!(minute.parse::<u32>().unwrap() < 60);
    }
}
