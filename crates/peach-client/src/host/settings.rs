//! Device preferences stay out of the game state and its deterministic replays.
use crate::Hud;
use std::{fs, io, path::PathBuf};

#[derive(Default)]
pub(super) struct Settings {
    path: Option<PathBuf>,
    saved: String,
}

impl Settings {
    pub(super) fn load(dir: Option<PathBuf>, hud: &mut Hud) -> Self {
        let path = dir.map(|p| {
            let mut name = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.file_stem().map(|s| s.to_owned()))
                .unwrap_or_else(|| "client".into());
            name.push(".settings");
            p.join(name)
        });
        if let Some(path) = &path {
            match fs::read_to_string(path) {
                Ok(text) if !hud.apply_settings(&text) => {
                    eprintln!("Ignoring invalid settings in {}", path.display());
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    eprintln!("Cannot read settings from {}: {e}", path.display());
                }
                _ => {}
            }
        }
        Self {
            path,
            saved: hud.encode_settings(),
        }
    }

    pub(super) fn save(&mut self, hud: &Hud) {
        let Some(path) = &self.path else { return };
        let text = hud.encode_settings();
        if self.saved == text {
            return;
        }
        let write = || -> io::Result<()> {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            // Replace the previous complete file only after the new one has been written.
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            fs::write(&temp, &text)?;
            fs::rename(temp, path)
        };
        match write() {
            Ok(()) => self.saved = text,
            Err(e) => eprintln!("Cannot save settings to {}: {e}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_without_restoring_the_game_or_menu() {
        let dir = std::env::temp_dir().join(format!("peach-settings-{}", std::process::id()));
        let mut hud = Hud::default();
        let mut settings = Settings::load(Some(dir.clone()), &mut hud);
        hud.paused = true;
        hud.sensitivity = 1.25;
        settings.save(&hud);
        hud.low_quality = true;
        hud.frame_rate = crate::FrameRate::Fps60;
        settings.save(&hud);
        let mut reopened = Hud::default();
        Settings::load(Some(dir.clone()), &mut reopened);
        assert!(reopened.low_quality);
        assert_eq!(reopened.sensitivity, 1.25);
        assert_eq!(reopened.frame_rate, crate::FrameRate::Fps60);
        assert!(!reopened.paused);
        fs::remove_file(settings.path.unwrap()).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
