//! Session power actions dispatched cleanly without blocking the Wayland event loop.

use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Suspend,
    Logout,
    Reboot,
    Shutdown,
}

impl PowerAction {
    pub const ALL: [Self; 5] = [
        Self::Lock,
        Self::Suspend,
        Self::Logout,
        Self::Reboot,
        Self::Shutdown,
    ];

    pub fn label(self, pt_br: bool) -> &'static str {
        if pt_br {
            match self {
                Self::Lock => "Bloquear",
                Self::Suspend => "Suspender",
                Self::Logout => "Encerrar sessão",
                Self::Reboot => "Reiniciar",
                Self::Shutdown => "Desligar",
            }
        } else {
            match self {
                Self::Lock => "Lock",
                Self::Suspend => "Suspend",
                Self::Logout => "Log out",
                Self::Reboot => "Reboot",
                Self::Shutdown => "Shut down",
            }
        }
    }

    /// Actions that interrupt running work require a second click to confirm.
    pub fn needs_confirm(self) -> bool {
        matches!(self, Self::Logout | Self::Reboot | Self::Shutdown)
    }

    pub fn execute(self) {
        match self {
            Self::Lock => {
                if !spawn_first(&[
                    ("hyprlock", &[]),
                    ("swaylock", &[]),
                    ("loginctl", &["lock-session"]),
                ]) {
                    eprintln!("astatine: no screen locker found (tried hyprlock, swaylock, loginctl)");
                }
            }
            Self::Suspend => {
                let _ = spawn_first(&[("systemctl", &["suspend"]), ("loginctl", &["suspend"])]);
            }
            Self::Logout => {
                if !spawn_first(&[("hyprctl", &["dispatch", "exit"])]) {
                    if let Ok(sid) = std::env::var("XDG_SESSION_ID") {
                        let _ = Command::new("loginctl")
                            .args(["terminate-session", sid.trim()])
                            .spawn();
                    }
                }
            }
            Self::Reboot => {
                let _ = spawn_first(&[("systemctl", &["reboot"]), ("loginctl", &["reboot"])]);
            }
            Self::Shutdown => {
                let _ = spawn_first(&[("systemctl", &["poweroff"]), ("loginctl", &["poweroff"])]);
            }
        }
    }
}

fn spawn_first(candidates: &[(&str, &[&str])]) -> bool {
    for (bin, args) in candidates {
        if Command::new(bin)
            .args(*args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
        {
            return true;
        }
    }
    false
}
