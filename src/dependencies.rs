use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

pub const BYEDPI_VERSION: &str = "0.17.3";
pub const PROXIFYRE_VERSION: &str = "2.7.0";
const BYEDPI_URL: &str =
    "https://github.com/hufrea/byedpi/releases/download/v0.17.3/byedpi-17.3-x86_64-w64.zip";
const BYEDPI_ZIP_SHA: &str = "70d2c94147193cb915f9c6eb5144b8d404dacbcfa90bda2383b6b211afafa456";
const BYEDPI_FILES: &[(&str, &str)] = &[(
    "ciadpi.exe",
    "eb53ceeeb981cc6735ac24bb1e51e725280b86630e80fdf19ddc4ee4a5b54ef4",
)];
const PROXIFYRE_URL: &str =
    "https://github.com/wiresock/proxifyre/releases/download/v2.7.0/ProxiFyre-v2.7.0-x64.zip";
const PROXIFYRE_ZIP_SHA: &str = "29a41f6f1d6e79225274ad30450da4cdbcdc0652fa4f0819f35157541978764f";
const PROXIFYRE_FILES: &[(&str, &str)] = &[
    (
        "ProxiFyre.exe",
        "38cf8e77a42d1c323d6a51503ee01e773a5aa9a72d3f578556265806761496f4",
    ),
    (
        "ProxiFyre.exe.config",
        "feb7b159597d51a915d659a56599aa74d8b2104056b9e77f7fd9e1992600eeb4",
    ),
    (
        "ProxiFyre.Configuration.dll",
        "38db690fa5e2175869ff92373760000247689cd121ac688fd2bed321cf7039f2",
    ),
    (
        "socksify.dll",
        "97dab329e12162f879cc7fb2fa0ae830ce183f4cea1cb4c28a607baaf1d3ed16",
    ),
    (
        "Newtonsoft.Json.dll",
        "e1e27af7b07eeedf5ce71a9255f0422816a6fc5849a483c6714e1b472044fa9d",
    ),
    (
        "NLog.dll",
        "4b1d3cf9f1f3c4a6ead141243069162172e9ef48ba1a9bf4f7ccd618b8194b5c",
    ),
    (
        "NLog.config",
        "59bab15613e5f02c878c6bd2360f3169d324e888de0dc4645f7c5960012e0da0",
    ),
    (
        "Topshelf.dll",
        "bd70a5832124e36840452ff46e442efa0a09a4ceba842aea72c79b2d322d7fe8",
    ),
];
const SETUP_URL: &str = "https://github.com/wiresock/proxifyre/releases/download/v2.7.0/ProxiFyre-2.7.0-win-x64-setup.exe";
const SETUP_SHA: &str = "7c039aad30b967a9a5acc773cd066f7474477a56bea896a9c044916b733f6465";

#[derive(Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub byedpi: PathBuf,
    pub proxifyre: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
            .unwrap_or_else(|| std::env::temp_dir().join("discord-dpi-preview"));
        let root = base.join("DiscordDPI");
        Self {
            byedpi: root.join(format!("byedpi-{BYEDPI_VERSION}")),
            proxifyre: root.join(format!("proxifyre-{PROXIFYRE_VERSION}")),
            root,
        }
    }

    pub fn verify(&self) -> Result<()> {
        verify_files(&self.byedpi, BYEDPI_FILES)?;
        verify_files(&self.proxifyre, PROXIFYRE_FILES)
    }

    pub async fn prepare(&self) -> Result<()> {
        if self.verify().is_ok() {
            return Ok(());
        }
        let client = download_client()?;
        let byedpi = download_verified(&client, BYEDPI_URL, BYEDPI_ZIP_SHA).await?;
        let proxifyre = download_verified(&client, PROXIFYRE_URL, PROXIFYRE_ZIP_SHA).await?;
        extract_verified(&byedpi, &self.byedpi, BYEDPI_FILES)?;
        extract_verified(&proxifyre, &self.proxifyre, PROXIFYRE_FILES)?;
        self.verify()
    }

    pub async fn installer(&self) -> Result<PathBuf> {
        let path = self.root.join("ProxiFyre-2.7.0-win-x64-setup.exe");
        let bytes = download_verified(&download_client()?, SETUP_URL, SETUP_SHA).await?;
        std::fs::create_dir_all(&self.root)?;
        write_file(&path, &bytes)?;
        Ok(path)
    }
}

fn download_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .user_agent(concat!("DiscordDPI/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(90))
        .build()?)
}

async fn download_verified(client: &reqwest::Client, url: &str, expected: &str) -> Result<Vec<u8>> {
    let mut response = client
        .get(url)
        .send()
        .await
        .context("Bileşen indirilemedi. GitHub bağlantısını kontrol et.")?
        .error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 16 * 1024 * 1024,
            "İndirilen dosya beklenen boyutu aşıyor."
        );
        bytes.extend_from_slice(&chunk);
    }
    verify_hash(&bytes, expected)?;
    Ok(bytes)
}

fn verify_hash(bytes: &[u8], expected: &str) -> Result<()> {
    ensure!(
        format!("{:x}", Sha256::digest(bytes)) == expected,
        "SHA-256 doğrulaması başarısız. Dosya çalıştırılmayacak; tekrar Hazırla'yı kullan."
    );
    Ok(())
}

fn verify_files(folder: &Path, files: &[(&str, &str)]) -> Result<()> {
    for (name, hash) in files {
        let bytes = std::fs::read(folder.join(name))
            .with_context(|| format!("{name} eksik. Önce Hazırla'yı kullan."))?;
        verify_hash(&bytes, hash).with_context(|| format!("{name} doğrulanamadı."))?;
    }
    Ok(())
}

fn extract_verified(bytes: &[u8], folder: &Path, files: &[(&str, &str)]) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    // Read a closed filename list rather than extracting archive-controlled paths.
    let mut verified = Vec::new();
    for (name, hash) in files {
        let file = archive.by_name(name)?;
        ensure!(
            file.size() <= 16 * 1024 * 1024,
            "Arşiv girdisi fazla büyük."
        );
        let mut bytes = Vec::new();
        file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        verify_hash(&bytes, hash)?;
        verified.push((name, bytes));
    }
    std::fs::create_dir_all(folder)?;
    for (name, bytes) in verified {
        write_file(&folder.join(name), &bytes)?;
    }
    Ok(())
}

pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension("download");
    std::fs::write(&temporary, bytes)?;
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(temporary, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupt_download_is_rejected() {
        assert!(verify_hash(b"corrupt", BYEDPI_ZIP_SHA).is_err());
        assert!(
            verify_hash(
                b"",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            )
            .is_ok()
        );
    }

    #[test]
    fn zip_cannot_extract_unlisted_or_traversal_files() {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("../escape.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"malicious").unwrap();
        let zip = writer.finish().unwrap().into_inner();
        let folder =
            std::env::temp_dir().join(format!("discorddpi-zip-test-{}", std::process::id()));
        assert!(extract_verified(&zip, &folder, BYEDPI_FILES).is_err());
        assert!(!folder.exists());
    }

    #[tokio::test]
    #[ignore = "downloads pinned official Windows release archives"]
    async fn official_windows_payloads_pass_all_pinned_hashes() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("discorddpi-payload-test-{nonce}"));
        let paths = Paths {
            byedpi: root.join("byedpi"),
            proxifyre: root.join("proxifyre"),
            root,
        };
        paths.prepare().await.unwrap();
        paths.verify().unwrap();
        std::fs::write(paths.proxifyre.join("socksify.dll"), b"changed").unwrap();
        assert!(paths.verify().is_err());
        std::fs::remove_dir_all(paths.root).unwrap();
    }
}
