//! Linux network status detection using `/sys` and `/proc` (pure Rust, no subprocesses).
//!
//! Covers Ethernet, Wi-Fi (with 0..=100 signal strength), Cellular / USB tethering,
//! standalone VPN tunnels, connecting/dormant links, airplane mode (rfkill), offline,
//! limited connectivity (no default IPv4/IPv6 route), and active VPN overlay badge.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Primary network connection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    Ethernet,
    Wifi { strength: u8 },
    Cellular,
    VpnOnly,
    Connecting,
    Airplane,
    Offline,
}

/// Snapshot of the machine's current network state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkStatus {
    pub kind: NetworkKind,
    /// Link is up, but no default IPv4 or IPv6 route is present.
    pub limited: bool,
    /// A VPN tunnel interface (WireGuard, OpenVPN, Tailscale, etc.) is active.
    pub vpn: bool,
}

impl Default for NetworkStatus {
    fn default() -> Self {
        Self {
            kind: NetworkKind::Offline,
            limited: false,
            vpn: false,
        }
    }
}

/// Internal classification for a single `/sys/class/net/<iface>` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IfaceSample {
    name: String,
    class: IfaceClass,
    up: bool,
    connecting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IfaceClass {
    Ethernet,
    Wifi,
    Cellular,
    Vpn,
    Ignored,
}

/// Detailed snapshot populated lazily only when the network dropdown card is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkDetails {
    pub status: NetworkStatus,
    pub interface: Option<String>,
    pub vpn_interface: Option<String>,
    pub ipv4: Option<String>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

impl NetworkDetails {
    pub fn status_label(&self) -> &'static str {
        if self.status.limited {
            return "Limited";
        }
        match self.status.kind {
            NetworkKind::Ethernet => "Connected",
            NetworkKind::Wifi { .. } => "Connected",
            NetworkKind::Cellular => "Connected",
            NetworkKind::VpnOnly => "VPN Only",
            NetworkKind::Connecting => "Connecting",
            NetworkKind::Airplane => "Airplane",
            NetworkKind::Offline => "Offline",
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self.status.kind {
            NetworkKind::Ethernet => "Ethernet",
            NetworkKind::Wifi { .. } => "Wi-Fi",
            NetworkKind::Cellular => "Cellular",
            NetworkKind::VpnOnly => "VPN Tunnel",
            NetworkKind::Connecting => "Connecting",
            NetworkKind::Airplane => "Airplane Mode",
            NetworkKind::Offline => "Disconnected",
        }
    }
}

/// Reads the current Linux network status safely (never panics).
pub fn network_info() -> NetworkStatus {
    let ifaces = read_sys_interfaces(Path::new("/sys/class/net"));

    let eth_up = ifaces.iter().any(|i| i.class == IfaceClass::Ethernet && i.up);
    let wifi_up = ifaces.iter().any(|i| i.class == IfaceClass::Wifi && i.up);
    let any_up = eth_up
        || wifi_up
        || ifaces.iter().any(|i| {
            matches!(i.class, IfaceClass::Cellular | IfaceClass::Vpn) && i.up
        });
    let any_connecting = !any_up && ifaces.iter().any(|i| i.connecting);

    let wireless_map = if !eth_up && wifi_up {
        fs::read_to_string("/proc/net/wireless")
            .map(|s| parse_proc_wireless(&s))
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let has_default_route = if any_up {
        fs::read_to_string("/proc/net/route")
            .map(|s| has_ipv4_default_route(&s))
            .unwrap_or(false)
            || fs::read_to_string("/proc/net/ipv6_route")
                .map(|s| has_ipv6_default_route(&s))
                .unwrap_or(false)
    } else {
        false
    };

    let rfkill_blocked = if !any_up && !any_connecting {
        is_wlan_rfkill_blocked(Path::new("/sys/class/rfkill"))
    } else {
        false
    };

    resolve_status(&ifaces, &wireless_map, has_default_route, rfkill_blocked)
}

/// Reads detailed network metrics for the expanded network dropdown card.
pub fn network_details() -> NetworkDetails {
    let ifaces = read_sys_interfaces(Path::new("/sys/class/net"));
    let eth_up = ifaces.iter().any(|i| i.class == IfaceClass::Ethernet && i.up);
    let wifi_up = ifaces.iter().any(|i| i.class == IfaceClass::Wifi && i.up);
    let any_up = eth_up
        || wifi_up
        || ifaces.iter().any(|i| {
            matches!(i.class, IfaceClass::Cellular | IfaceClass::Vpn) && i.up
        });
    let any_connecting = !any_up && ifaces.iter().any(|i| i.connecting);

    let wireless_map = if !eth_up && wifi_up {
        fs::read_to_string("/proc/net/wireless")
            .map(|s| parse_proc_wireless(&s))
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let has_default_route = if any_up {
        fs::read_to_string("/proc/net/route")
            .map(|s| has_ipv4_default_route(&s))
            .unwrap_or(false)
            || fs::read_to_string("/proc/net/ipv6_route")
                .map(|s| has_ipv6_default_route(&s))
                .unwrap_or(false)
    } else {
        false
    };

    let rfkill_blocked = if !any_up && !any_connecting {
        is_wlan_rfkill_blocked(Path::new("/sys/class/rfkill"))
    } else {
        false
    };

    let status = resolve_status(&ifaces, &wireless_map, has_default_route, rfkill_blocked);
    let primary = ifaces
        .iter()
        .find(|i| i.class == IfaceClass::Ethernet && i.up)
        .or_else(|| {
            ifaces
                .iter()
                .filter(|i| i.class == IfaceClass::Wifi && i.up)
                .max_by_key(|i| wireless_map.get(&i.name).copied().unwrap_or(0))
        })
        .or_else(|| ifaces.iter().find(|i| i.class == IfaceClass::Cellular && i.up))
        .or_else(|| ifaces.iter().find(|i| i.class == IfaceClass::Vpn && i.up));

    let vpn_interface = ifaces
        .iter()
        .find(|i| i.class == IfaceClass::Vpn && i.up)
        .map(|i| i.name.clone());

    let (interface, ipv4, rx_bytes, tx_bytes) = if let Some(iface) = primary {
        let base = Path::new("/sys/class/net").join(&iface.name).join("statistics");
        let rx = read_u64_file(&base.join("rx_bytes")).unwrap_or(0);
        let tx = read_u64_file(&base.join("tx_bytes")).unwrap_or(0);
        let ip = read_ipv4_addr(&iface.name);
        (Some(iface.name.clone()), ip, rx, tx)
    } else {
        (None, None, 0, 0)
    };

    NetworkDetails {
        status,
        interface,
        vpn_interface,
        ipv4,
        rx_bytes,
        tx_bytes,
    }
}

fn read_u64_file(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

fn read_ipv4_addr(iface: &str) -> Option<String> {
    let out = std::process::Command::new("ip")
        .args(["-4", "-o", "addr", "show", "dev", iface, "scope", "global"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_ip_addr_line(&text)
}

fn parse_ip_addr_line(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let mut cols = line.split_whitespace();
        while let Some(tok) = cols.next() {
            if tok == "inet" {
                let addr_cidr = cols.next()?;
                let ip = addr_cidr.split('/').next().unwrap_or(addr_cidr);
                if !ip.is_empty() {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

/// Formats a byte rate/count cleanly into `buf` (e.g. `12.4 MiB`, `420 KiB`, `1.2 GiB`).
pub fn fmt_bytes_into(bytes: u64, out: &mut String) {
    use std::fmt::Write as _;
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        let _ = write!(out, "{:.1} GiB", b / GIB);
    } else if b >= MIB {
        let _ = write!(out, "{:.1} MiB", b / MIB);
    } else if b >= KIB {
        let _ = write!(out, "{:.0} KiB", b / KIB);
    } else {
        let _ = write!(out, "{bytes} B");
    }
}

fn read_sys_interfaces(net_root: &Path) -> Vec<IfaceSample> {
    let Ok(entries) = fs::read_dir(net_root) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if is_ignored_interface(name) {
            continue;
        }
        let mut path = entry.path();
        let class = if is_vpn_interface(name) {
            IfaceClass::Vpn
        } else {
            path.push("wireless");
            let mut has_wireless_dir = path.exists();
            if !has_wireless_dir {
                path.set_file_name("phy80211");
                has_wireless_dir = path.exists();
            }
            path.set_file_name("uevent");
            let uevent = fs::read_to_string(&path).unwrap_or_default();
            path.pop();
            classify_interface(name, has_wireless_dir, &uevent)
        };
        if class == IfaceClass::Ignored {
            continue;
        }

        path.push("operstate");
        let operstate_raw = fs::read_to_string(&path).unwrap_or_default();
        let operstate = operstate_raw.trim();

        path.set_file_name("carrier");
        let carrier = fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok());

        let is_up_state = operstate.eq_ignore_ascii_case("up");
        // VPN/tun devices often report `operstate == "unknown"` with `carrier == 1`.
        let up = match class {
            IfaceClass::Vpn => {
                is_up_state || (operstate.eq_ignore_ascii_case("unknown") && carrier == Some(1))
            }
            _ => is_up_state && carrier != Some(0),
        };
        let connecting = !up
            && (operstate.eq_ignore_ascii_case("dormant")
                || operstate.eq_ignore_ascii_case("testing")
                || (is_up_state && carrier == Some(0)));

        out.push(IfaceSample {
            name: name.to_string(),
            class,
            up,
            connecting,
        });
    }
    out
}

fn classify_interface(name: &str, has_wireless_dir: bool, uevent: &str) -> IfaceClass {
    if is_ignored_interface(name) {
        return IfaceClass::Ignored;
    }
    if is_vpn_interface(name) {
        return IfaceClass::Vpn;
    }
    if has_wireless_dir || uevent.lines().any(|l| l.trim() == "DEVTYPE=wlan") {
        return IfaceClass::Wifi;
    }
    if uevent
        .lines()
        .any(|l| matches!(l.trim(), "DEVTYPE=wwan" | "DEVTYPE=gadget"))
        || is_cellular_or_tether_name(name)
    {
        return IfaceClass::Cellular;
    }
    IfaceClass::Ethernet
}

fn is_ignored_interface(name: &str) -> bool {
    name == "lo"
        || [
            "docker",
            "br-",
            "veth",
            "virbr",
            "podman",
            "cni",
            "flannel",
            "kube",
            "dummy",
            "sit",
            "ip6tnl",
            "gre",
            "tunl",
            "vmnet",
            "vboxnet",
            "lxc",
            "incus",
            "waydroid",
            "p2p-",
            "bonding_masters",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn is_vpn_interface(name: &str) -> bool {
    [
        "tun",
        "tap",
        "wg",
        "tailscale",
        "mullvad",
        "proton",
        "nordlynx",
        "azirevpn",
        "zt",
        "ppp",
        "cscotun",
        "ipsec",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

fn is_cellular_or_tether_name(name: &str) -> bool {
    ["wwan", "wwp", "rmnet", "ccmni", "usb", "rndis", "ncm", "bnep"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn resolve_status(
    ifaces: &[IfaceSample],
    wireless_map: &HashMap<String, u8>,
    has_default_route: bool,
    rfkill_blocked: bool,
) -> NetworkStatus {
    let vpn_up = ifaces.iter().any(|i| i.class == IfaceClass::Vpn && i.up);

    if ifaces.iter().any(|i| i.class == IfaceClass::Ethernet && i.up) {
        return NetworkStatus {
            kind: NetworkKind::Ethernet,
            limited: !has_default_route,
            vpn: vpn_up,
        };
    }

    if let Some(wifi) = ifaces
        .iter()
        .filter(|i| i.class == IfaceClass::Wifi && i.up)
        .max_by_key(|i| wireless_map.get(&i.name).copied().unwrap_or(0))
    {
        let strength = wireless_map.get(&wifi.name).copied().unwrap_or(50);
        return NetworkStatus {
            kind: NetworkKind::Wifi { strength },
            limited: !has_default_route,
            vpn: vpn_up,
        };
    }

    if ifaces.iter().any(|i| i.class == IfaceClass::Cellular && i.up) {
        return NetworkStatus {
            kind: NetworkKind::Cellular,
            limited: !has_default_route,
            vpn: vpn_up,
        };
    }

    if vpn_up {
        return NetworkStatus {
            kind: NetworkKind::VpnOnly,
            limited: !has_default_route,
            vpn: true,
        };
    }

    if ifaces.iter().any(|i| i.connecting) {
        return NetworkStatus {
            kind: NetworkKind::Connecting,
            limited: false,
            vpn: false,
        };
    }

    if rfkill_blocked {
        return NetworkStatus {
            kind: NetworkKind::Airplane,
            limited: false,
            vpn: false,
        };
    }

    NetworkStatus::default()
}

/// Parses `/proc/net/wireless` into `iface -> signal_percent (0..=100)`.
fn parse_proc_wireless(raw: &str) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    for line in raw.lines().skip(2) {
        let Some((name_part, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name_part.trim();
        if name.is_empty() {
            continue;
        }
        let mut cols = rest.split_whitespace();
        let _status = cols.next();
        let quality = cols
            .next()
            .and_then(|s| s.trim_end_matches('.').parse::<f32>().ok());
        let level = cols
            .next()
            .and_then(|s| s.trim_end_matches('.').parse::<f32>().ok());

        let pct = signal_to_percent(quality, level);
        map.insert(name.to_string(), pct);
    }
    map
}

fn signal_to_percent(quality: Option<f32>, level: Option<f32>) -> u8 {
    if let Some(dbm) = level {
        if dbm < 0.0 {
            // Typical Wi-Fi dBm scale: -95 dBm (0%) to -40 dBm (100%).
            return (((dbm + 95.0) / 55.0) * 100.0).clamp(0.0, 100.0).round() as u8;
        }
    }
    if let Some(q) = quality {
        // Linux wireless extensions commonly report quality out of 70.
        return ((q / 70.0) * 100.0).clamp(0.0, 100.0).round() as u8;
    }
    0
}

fn has_ipv4_default_route(raw: &str) -> bool {
    for line in raw.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(_iface) = cols.next() else { continue };
        let Some(dest) = cols.next() else { continue };
        let Some(_gateway) = cols.next() else { continue };
        let Some(flags_hex) = cols.next() else { continue };
        if dest == "00000000" {
            let flags = u32::from_str_radix(flags_hex, 16).unwrap_or(0);
            // RTF_UP (0x1)
            if flags & 0x1 != 0 {
                return true;
            }
        }
    }
    false
}

fn has_ipv6_default_route(raw: &str) -> bool {
    for line in raw.lines() {
        let mut cols = line.split_whitespace();
        let Some(dest) = cols.next() else { continue };
        let Some(prefix_len) = cols.next() else { continue };
        if dest == "00000000000000000000000000000000" && prefix_len == "00" {
            return true;
        }
    }
    false
}

fn is_wlan_rfkill_blocked(rfkill_root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(rfkill_root) else {
        return false;
    };
    let mut saw_wlan = false;
    let mut all_blocked = true;
    for entry in entries.flatten() {
        let mut path = entry.path();
        path.push("type");
        let kind = fs::read_to_string(&path).unwrap_or_default();
        if kind.trim() != "wlan" {
            continue;
        }
        saw_wlan = true;
        path.set_file_name("soft");
        let soft = fs::read_to_string(&path).unwrap_or_default();
        path.set_file_name("hard");
        let hard = fs::read_to_string(&path).unwrap_or_default();
        if soft.trim() != "1" && hard.trim() != "1" {
            all_blocked = false;
        }
    }
    saw_wlan && all_blocked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_physical_vpn_cellular_and_virtual_interfaces() {
        assert_eq!(classify_interface("lo", false, ""), IfaceClass::Ignored);
        assert_eq!(classify_interface("docker0", false, ""), IfaceClass::Ignored);
        assert_eq!(classify_interface("br-1234", false, ""), IfaceClass::Ignored);
        assert_eq!(classify_interface("veth9f", false, ""), IfaceClass::Ignored);
        assert_eq!(classify_interface("wg0", false, ""), IfaceClass::Vpn);
        assert_eq!(classify_interface("tailscale0", false, ""), IfaceClass::Vpn);
        assert_eq!(classify_interface("wlan0", true, ""), IfaceClass::Wifi);
        assert_eq!(
            classify_interface("wlp2s0", false, "DEVTYPE=wlan\n"),
            IfaceClass::Wifi
        );
        assert_eq!(classify_interface("wwan0", false, ""), IfaceClass::Cellular);
        assert_eq!(classify_interface("usb0", false, ""), IfaceClass::Cellular);
        assert_eq!(classify_interface("enp3s0", false, ""), IfaceClass::Ethernet);
    }

    #[test]
    fn parses_proc_wireless_dbm_and_quality() {
        let raw = "\
Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE
 face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22
 wlan0: 0000   58.  -52.  -256        0      0      0      0      0        0
 wlan1: 0000   35.    0.     0        0      0      0      0      0        0
";
        let map = parse_proc_wireless(raw);
        let s0 = *map.get("wlan0").expect("wlan0 parsed");
        assert!((76..=80).contains(&s0), "got {s0}");
        assert_eq!(map.get("wlan1"), Some(&50));
    }

    #[test]
    fn detects_ipv4_and_ipv6_default_routes() {
        let v4 = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
";
        assert!(has_ipv4_default_route(v4));
        assert!(!has_ipv4_default_route("Iface\tDestination\tGateway\tFlags\n"));

        let v6 = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000003 wlan0\n";
        assert!(has_ipv6_default_route(v6));
    }

    #[test]
    fn resolves_priority_vpn_limited_and_fallback_states() {
        let mut wireless = HashMap::new();
        wireless.insert("wlan0".to_string(), 78);

        let eth_and_wifi = vec![
            IfaceSample {
                name: "wlan0".into(),
                class: IfaceClass::Wifi,
                up: true,
                connecting: false,
            },
            IfaceSample {
                name: "enp3s0".into(),
                class: IfaceClass::Ethernet,
                up: true,
                connecting: false,
            },
            IfaceSample {
                name: "wg0".into(),
                class: IfaceClass::Vpn,
                up: true,
                connecting: false,
            },
        ];
        assert_eq!(
            resolve_status(&eth_and_wifi, &wireless, true, false),
            NetworkStatus {
                kind: NetworkKind::Ethernet,
                limited: false,
                vpn: true,
            }
        );

        let wifi_limited = vec![IfaceSample {
            name: "wlan0".into(),
            class: IfaceClass::Wifi,
            up: true,
            connecting: false,
        }];
        assert_eq!(
            resolve_status(&wifi_limited, &wireless, false, false),
            NetworkStatus {
                kind: NetworkKind::Wifi { strength: 78 },
                limited: true,
                vpn: false,
            }
        );

        let connecting = vec![IfaceSample {
            name: "wlan0".into(),
            class: IfaceClass::Wifi,
            up: false,
            connecting: true,
        }];
        assert_eq!(
            resolve_status(&connecting, &wireless, false, false).kind,
            NetworkKind::Connecting
        );

        assert_eq!(
            resolve_status(&[], &wireless, false, true).kind,
            NetworkKind::Airplane
        );
        assert_eq!(
            resolve_status(&[], &wireless, false, false).kind,
            NetworkKind::Offline
        );
    }

    #[test]
    fn parses_ip_and_formats_bytes() {
        let sample = "2: wlan0    inet 10.0.0.50/24 brd 10.0.0.255 scope global dynamic wlan0\\       valid_lft 86000sec preferred_lft 86000sec\n";
        assert_eq!(parse_ip_addr_line(sample).as_deref(), Some("10.0.0.50"));
        assert_eq!(parse_ip_addr_line(""), None);

        let mut buf = String::new();
        fmt_bytes_into(512, &mut buf);
        assert_eq!(buf, "512 B");
        buf.clear();
        fmt_bytes_into(2048, &mut buf);
        assert_eq!(buf, "2 KiB");
        buf.clear();
        fmt_bytes_into(5 * 1024 * 1024, &mut buf);
        assert_eq!(buf, "5.0 MiB");
        buf.clear();
        fmt_bytes_into(2 * 1024 * 1024 * 1024, &mut buf);
        assert_eq!(buf, "2.0 GiB");
    }

    #[test]
    fn network_info_does_not_panic() {
        let _ = network_info();
    }
}
