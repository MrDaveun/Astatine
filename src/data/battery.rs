pub struct Battery {
    pub percent: String,
    pub state: String,
}

fn trim_in_place(s: &mut String) {
    let end = s.trim_end().len();
    s.truncate(end);
    let start = s.len() - s.trim_start().len();
    if start > 0 {
        s.drain(..start);
    }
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

        let mut path = entry.path();
        path.push("capacity");
        let Ok(mut percent) = std::fs::read_to_string(&path) else {
            continue;
        };

        path.set_file_name("status");
        let Ok(mut state) = std::fs::read_to_string(&path) else {
            continue;
        };

        trim_in_place(&mut percent);
        trim_in_place(&mut state);

        return Some(Battery { percent, state });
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
