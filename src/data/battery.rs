pub struct Battery {
    pub percent: String,
    pub state: String,
}

pub fn battery_info() -> Option<Battery> {
    let entries = std::fs::read_dir("/sys/class/power_supply/").ok()?;

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };

        if !name.starts_with("BAT") {
            continue;
        }

        let percent = match std::fs::read_to_string(entry.path().join("capacity")) {
            Ok(value) => value,
            Err(_) => continue,
        };

        let state = match std::fs::read_to_string(entry.path().join("status")) {
            Ok(value) => value,
            Err(_) => continue,
        };

        return Some(Battery {
            percent: percent.trim().to_string(),
            state: state.trim().to_string(),
        });
    }

    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn battery_info_does_not_panic_and_trims_fields() {
        if let Some(bat) = battery_info() {
            assert_eq!(bat.percent, bat.percent.trim());
            assert_eq!(bat.state, bat.state.trim());
            assert!(!bat.percent.is_empty());
        }
    }
}
