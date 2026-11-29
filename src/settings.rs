use crate::{discord::Channel, engine::Profile};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub channel: Channel,
    pub root: String,
    pub profile: Profile,
    pub close_to_tray: bool,
    pub tray_notice_seen: bool,
    pub start_with_windows: bool,
    pub start_hidden: bool,
    pub auto_connect: bool,
    pub open_discord: bool,
    pub window_size: [f32; 2],
    pub window_position: Option<[f32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            channel: Channel::Stable,
            root: Channel::Stable.default_root(),
            profile: Profile::default(),
            close_to_tray: true,
            tray_notice_seen: false,
            start_with_windows: false,
            start_hidden: false,
            auto_connect: false,
            open_discord: true,
            window_size: [540.0, 590.0],
            window_position: None,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error).context("Ayar dosyası okunamadı."),
        };
        let mut settings: Self =
            serde_json::from_slice(&bytes).context("Ayar dosyası geçersiz.")?;
        if settings.root.is_empty() {
            settings.root = settings.channel.default_root();
        }
        for (size, fallback) in settings.window_size.iter_mut().zip([540.0, 590.0]) {
            if !size.is_finite() || !(460.0..=2400.0).contains(size) {
                *size = fallback;
            }
        }
        if settings.window_position.is_some_and(|p| {
            p.iter()
                .any(|coordinate| !coordinate.is_finite() || coordinate.abs() > 32_000.0)
        }) {
            settings.window_position = None;
        }
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("tmp");
        let mut file = std::fs::File::create(&temporary)?;
        use std::io::Write;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        drop(file);
        crate::platform::replace_file(&temporary, path).context("Ayarlar kaydedilemedi.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_relaunch_and_replace_existing_file() {
        let path =
            std::env::temp_dir().join(format!("discorddpi-settings-{}.json", std::process::id()));
        let settings = Settings {
            root: "C:\\Kullanıcılar\\Çağrı\\Discord".into(),
            profile: Profile::OutOfBand,
            channel: Channel::Canary,
            auto_connect: true,
            window_position: Some([-1200.0, 80.0]),
            ..Default::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), settings);
        let changed = Settings {
            profile: Profile::HeaderSplit,
            ..settings
        };
        changed.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), changed);
        std::fs::write(&path, b"broken json").unwrap();
        assert!(Settings::load(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"broken json");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    }

    #[test]
    fn partial_settings_keep_safe_defaults_and_validate_geometry() {
        let path =
            std::env::temp_dir().join(format!("discorddpi-defaults-{}.json", std::process::id()));
        std::fs::write(
            &path,
            br#"{"window_size":[-5,100000],"window_position":[999999,10]}"#,
        )
        .unwrap();
        let settings = Settings::load(&path).unwrap();
        assert_eq!(settings.profile, Profile::HeaderSplit);
        assert!(settings.close_to_tray);
        assert!(!settings.start_with_windows && !settings.auto_connect);
        assert_eq!(settings.window_size, [540.0, 590.0]);
        assert_eq!(settings.window_position, None);
        std::fs::remove_file(path).unwrap();
    }
}
