use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Stable,
    Ptb,
    Canary,
}

impl Channel {
    pub const ALL: [Self; 3] = [Self::Stable, Self::Ptb, Self::Canary];

    pub fn folder(self) -> &'static str {
        match self {
            Self::Stable => "Discord",
            Self::Ptb => "DiscordPTB",
            Self::Canary => "DiscordCanary",
        }
    }

    pub fn executable(self) -> String {
        format!("{}.exe", self.folder())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Discord",
            Self::Ptb => "Discord PTB",
            Self::Canary => "Discord Canary",
        }
    }

    pub fn release_channel(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Ptb => "ptb",
            Self::Canary => "canary",
        }
    }

    pub fn default_root(self) -> String {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join(self.folder()).display().to_string())
            .unwrap_or_default()
    }
}

pub fn validate(root: &str, channel: Channel) -> Result<PathBuf> {
    crate::routing::discord_rule(root)?;
    let path = Path::new(root)
        .canonicalize()
        .context("Discord klasörü bulunamadı. Kurulum yolunu kontrol et.")?;
    ensure!(
        path.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(channel.folder())),
        "Seçilen Discord sürümü ile klasör adı uyuşmuyor."
    );
    ensure!(
        path.join("Update.exe").is_file(),
        "Bu klasörde Discord güncelleyicisi (Update.exe) bulunamadı."
    );
    let installed = std::fs::read_dir(&path)?.filter_map(Result::ok).any(|e| {
        e.file_name().to_string_lossy().starts_with("app-")
            && e.path().join(channel.executable()).is_file()
    });
    ensure!(
        installed,
        "Bu klasörde kurulu bir {} bulunamadı.",
        channel.label()
    );
    Ok(path)
}

pub fn launch(root: &Path, channel: Channel) -> Result<()> {
    crate::platform::require_windows()?;
    // Run as the current user. The updater and the client both match the folder rule.
    std::process::Command::new(root.join("Update.exe"))
        .arg("--processStart")
        .arg(channel.executable())
        .current_dir(root)
        .spawn()
        .context("Discord başlatılamadı.")?;
    Ok(())
}
