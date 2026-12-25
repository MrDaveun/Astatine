//! Asynchronous weather fetcher using `curl` and `wttr.in/?format=j1` (zero extra crates).
//!
//! Never blocks the Wayland event loop: fetches on a detached worker thread and
//! delivers parsed results over an `mpsc` channel. Fails silently when offline.

use std::fmt::Write as _;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Timelike;

use crate::data::config::WeatherUnit;

const MAX_JSON_BYTES: usize = 512 * 1024;
const RETRY_ON_ERROR: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherCondition {
    ClearDay,
    ClearNight,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloudy,
    Fog,
    Rain,
    Storm,
    Snow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeatherData {
    pub temp_c: f32,
    pub temp_f: f32,
    pub condition: WeatherCondition,
    pub city: String,
    pub description: String,
}

impl WeatherData {
    /// Formats temperature matching the reference style (e.g. `24.7°C` or `76°F`).
    pub fn write_temp(&self, unit: WeatherUnit, out: &mut String) {
        out.clear();
        match unit {
            WeatherUnit::Celsius => {
                let _ = write!(out, "{:.1}°C", self.temp_c);
            }
            WeatherUnit::Fahrenheit => {
                let _ = write!(out, "{:.0}°F", self.temp_f);
            }
        }
    }
}

/// Non-blocking weather poller managed from the main event loop.
pub struct WeatherLoader {
    current: Option<WeatherData>,
    rx: Option<Receiver<Option<WeatherData>>>,
    last_attempt: Option<Instant>,
    last_success: Option<Instant>,
    last_location: String,
}

impl WeatherLoader {
    pub fn new() -> Self {
        Self {
            current: None,
            rx: None,
            last_attempt: None,
            last_success: None,
            last_location: String::new(),
        }
    }

    pub fn current(&self) -> Option<&WeatherData> {
        self.current.as_ref()
    }

    #[cfg(test)]
    pub fn set_for_test(&mut self, data: Option<WeatherData>) {
        self.current = data;
    }

    pub fn force_refresh(&mut self, location: &str) {
        if self.rx.is_some() {
            return;
        }
        self.spawn_fetch(location);
    }

    /// Polls any in-flight request and starts a new one when due.
    /// Returns `true` if the displayed weather changed.
    pub fn poll(&mut self, enabled: bool, location: &str, refresh_minutes: u16) -> bool {
        if !enabled {
            return false;
        }
        let mut changed = false;

        if let Some(rx) = self.rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => {
                    self.rx = None;
                    if let Some(data) = result {
                        if self.current.as_ref() != Some(&data) {
                            changed = true;
                        }
                        self.current = Some(data);
                        self.last_success = Some(Instant::now());
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if self.rx.is_some() {
            return changed;
        }

        let loc_changed = self.last_location != location;
        let refresh_interval = Duration::from_secs(refresh_minutes.clamp(5, 120) as u64 * 60);
        let due = if loc_changed || self.last_attempt.is_none() {
            true
        } else if let Some(ok_at) = self.last_success {
            ok_at.elapsed() >= refresh_interval
        } else {
            self.last_attempt
                .is_some_and(|t| t.elapsed() >= RETRY_ON_ERROR)
        };

        if due {
            self.spawn_fetch(location);
        }
        changed
    }

    fn spawn_fetch(&mut self, location: &str) {
        self.last_location.clear();
        self.last_location.push_str(location);
        self.last_attempt = Some(Instant::now());
        let loc_owned = location.to_string();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let _ = thread::Builder::new()
            .name("astatine-weather".into())
            .spawn(move || {
                let data = fetch_wttr(&loc_owned);
                let _ = tx.send(data);
            });
    }
}

impl Default for WeatherLoader {
    fn default() -> Self {
        Self::new()
    }
}

fn fetch_wttr(location: &str) -> Option<WeatherData> {
    let url = build_wttr_url(location);
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "6",
            "--max-filesize",
            "524288",
            "--",
            &url,
        ])
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.is_empty() || output.stdout.len() > MAX_JSON_BYTES
    {
        return None;
    }
    let body = std::str::from_utf8(&output.stdout).ok()?;
    let hour = chrono::Local::now().hour();
    let is_night = !(6..18).contains(&hour);
    parse_wttr_json(body, is_night)
}

fn build_wttr_url(location: &str) -> String {
    let trimmed = location.trim();
    if trimmed.is_empty() {
        return "https://wttr.in/?format=j1".to_string();
    }
    let mut encoded = String::with_capacity(trimmed.len() + 16);
    for b in trimmed.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b',' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                let _ = write!(encoded, "%{b:02X}");
            }
        }
    }
    format!("https://wttr.in/{encoded}?format=j1")
}

/// Minimal zero-dependency parser for the `current_condition` section of `wttr.in/?format=j1`.
pub fn parse_wttr_json(json: &str, is_night: bool) -> Option<WeatherData> {
    let cond_start = json.find("\"current_condition\"")?;
    let cond_slice = &json[cond_start..];
    let temp_c = extract_json_str(cond_slice, "temp_C")?
        .parse::<f32>()
        .ok()?;
    let temp_f = extract_json_str(cond_slice, "temp_F")
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(temp_c * 9.0 / 5.0 + 32.0);
    let code = extract_json_str(cond_slice, "weatherCode")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(113);
    let description = extract_nested_value(cond_slice, "weatherDesc").unwrap_or_default();
    let city = json
        .find("\"nearest_area\"")
        .and_then(|idx| extract_nested_value(&json[idx..], "areaName"))
        .unwrap_or_default();

    Some(WeatherData {
        temp_c,
        temp_f,
        condition: map_wwo_code(code, is_night),
        city,
        description,
    })
}

fn map_wwo_code(code: u32, is_night: bool) -> WeatherCondition {
    match code {
        113 => {
            if is_night {
                WeatherCondition::ClearNight
            } else {
                WeatherCondition::ClearDay
            }
        }
        116 => {
            if is_night {
                WeatherCondition::PartlyCloudyNight
            } else {
                WeatherCondition::PartlyCloudyDay
            }
        }
        119 | 122 => WeatherCondition::Cloudy,
        143 | 248 | 260 => WeatherCondition::Fog,
        179 | 182 | 185 | 227 | 230 | 323 | 326 | 329 | 332 | 335 | 338 | 350 | 368 | 371
        | 374 | 377 => WeatherCondition::Snow,
        200 | 386 | 389 | 392 | 395 => WeatherCondition::Storm,
        176 | 263 | 266 | 281 | 284 | 293 | 296 | 299 | 302 | 305 | 308 | 311 | 314 | 317
        | 320 | 353 | 356 | 359 | 362 | 365 => WeatherCondition::Rain,
        _ => {
            if is_night {
                WeatherCondition::ClearNight
            } else {
                WeatherCondition::ClearDay
            }
        }
    }
}

/// Extracts `"key": "value"` (handles optional whitespace after `:`).
fn extract_json_str<'a>(haystack: &'a str, key: &str) -> Option<&'a str> {
    let mut needle = String::with_capacity(key.len() + 2);
    needle.push('"');
    needle.push_str(key);
    needle.push('"');

    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(&needle) {
        let after_key = offset + pos + needle.len();
        let rest = haystack[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_part = after_colon.trim_start();
            if let Some(inner) = val_part.strip_prefix('"') {
                let end = inner.find('"')?;
                return Some(&inner[..end]);
            }
        }
        offset = after_key;
    }
    None
}

/// Extracts `wttr.in`'s array-wrapped `"key": [ { "value": "..." } ]`.
fn extract_nested_value(haystack: &str, key: &str) -> Option<String> {
    let mut needle = String::with_capacity(key.len() + 2);
    needle.push('"');
    needle.push_str(key);
    needle.push('"');
    let idx = haystack.find(&needle)?;
    let slice = &haystack[idx + needle.len()..];
    extract_json_str(slice, "value").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"{
        "current_condition": [{
            "temp_C": "24.7",
            "temp_F": "76",
            "weatherCode": "113",
            "weatherDesc": [{ "value": "Clear" }]
        }],
        "nearest_area": [{
            "areaName": [{ "value": "Curitiba" }]
        }]
    }"#;

    #[test]
    fn parses_wttr_json_and_maps_day_night() {
        let night = parse_wttr_json(SAMPLE_JSON, true).expect("parsed night weather");
        assert!((night.temp_c - 24.7).abs() < 0.01);
        assert_eq!(night.condition, WeatherCondition::ClearNight);
        assert_eq!(night.city, "Curitiba");
        assert_eq!(night.description, "Clear");

        let mut buf = String::new();
        night.write_temp(WeatherUnit::Celsius, &mut buf);
        assert_eq!(buf, "24.7°C");
        night.write_temp(WeatherUnit::Fahrenheit, &mut buf);
        assert_eq!(buf, "76°F");

        let day = parse_wttr_json(SAMPLE_JSON, false).expect("parsed day weather");
        assert_eq!(day.condition, WeatherCondition::ClearDay);
    }

    #[test]
    fn encodes_custom_location_url() {
        assert_eq!(build_wttr_url(""), "https://wttr.in/?format=j1");
        assert_eq!(
            build_wttr_url("São Paulo"),
            "https://wttr.in/S%C3%A3o+Paulo?format=j1"
        );
    }

    #[test]
    fn maps_weather_codes() {
        assert_eq!(map_wwo_code(116, false), WeatherCondition::PartlyCloudyDay);
        assert_eq!(map_wwo_code(116, true), WeatherCondition::PartlyCloudyNight);
        assert_eq!(map_wwo_code(119, false), WeatherCondition::Cloudy);
        assert_eq!(map_wwo_code(248, false), WeatherCondition::Fog);
        assert_eq!(map_wwo_code(296, false), WeatherCondition::Rain);
        assert_eq!(map_wwo_code(389, false), WeatherCondition::Storm);
        assert_eq!(map_wwo_code(332, false), WeatherCondition::Snow);
    }
}
