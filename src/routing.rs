use anyhow::{Result, ensure};
use serde_json::{Value, json};

/// ProxiFyre path rules are substrings, so the final separator is essential.
/// This accepts only a Discord installation, never an empty or broad catch-all.
pub fn discord_rule(root: &str) -> Result<String> {
    let root = root.replace('/', "\\");
    let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
    let root = root.trim_end_matches('\\');
    let bytes = root.as_bytes();
    ensure!(
        bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\",
        "Discord klasörü yerel, mutlak bir Windows yolu olmalı."
    );
    ensure!(
        !root[3..].contains([':', '*', '?', '"', '\0'])
            && root
                .split('\\')
                .all(|s| !s.is_empty() && s != "." && s != ".." && !s.ends_with([' ', '.'])),
        "Discord klasör yolu geçersiz."
    );
    let name = root.rsplit('\\').next().unwrap_or_default();
    ensure!(
        ["Discord", "DiscordPTB", "DiscordCanary"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n)),
        "Klasörün adı Discord, DiscordPTB veya DiscordCanary olmalı."
    );
    Ok(format!("{root}\\"))
}

pub fn config(root: &str, port: u16) -> Result<Value> {
    ensure!(port != 0, "Proxy portu sıfır olamaz.");
    Ok(json!({
        "logLevel": "Info",
        "bypassLan": false,
        "proxies": [{
            "appNames": [discord_rule(root)?],
            "socks5ProxyEndpoint": format!("127.0.0.1:{port}"),
            "socks5Transport": "TCP",
            "supportedProtocols": ["TCP", "UDP"],
            "supportedAddressFamilies": ["IPv4", "IPv6"]
        }],
        "excludes": [],
        "dns": { "mode": "Direct" }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_discord_folder_matches_including_updates() {
        let c = config(r"C:\Users\Ada\AppData\Local\Discord", 1080).unwrap();
        let rule = c["proxies"][0]["appNames"][0]
            .as_str()
            .unwrap()
            .to_lowercase();
        assert!(
            r"c:\users\ada\appdata\local\Discord\Update.exe"
                .to_lowercase()
                .contains(&rule)
        );
        assert!(
            !format!("{}Backup\\Other.exe", rule.trim_end_matches('\\'))
                .to_lowercase()
                .contains(&rule)
        );
        assert_eq!(c["proxies"].as_array().unwrap().len(), 1);
        assert_eq!(c["proxies"][0]["appNames"].as_array().unwrap().len(), 1);
        assert_eq!(c["proxies"][0]["supportedProtocols"], json!(["TCP", "UDP"]));
        assert_eq!(
            c["proxies"][0]["supportedAddressFamilies"],
            json!(["IPv4", "IPv6"])
        );
        assert_eq!(c["dns"]["mode"], "Direct");
    }

    #[test]
    fn rejects_broad_and_ambiguous_paths() {
        for root in [
            "",
            " ",
            r"C:\",
            r"C:\Users",
            "Discord",
            r"C:\Users\..\Discord",
            r"\\server\Discord",
            r"C:\*\Discord",
            r"C:\Users\Discord.",
            r"C:\Users\Discord\..\Discord",
        ] {
            assert!(discord_rule(root).is_err(), "accepted {root:?}");
        }
    }

    #[test]
    fn normalizes_extended_path_without_matching_siblings() {
        assert_eq!(
            discord_rule(r"\\?\C:\Users\Ada\DiscordCanary\").unwrap(),
            "C:\\Users\\Ada\\DiscordCanary\\"
        );
        assert_eq!(
            discord_rule("D:/Uygulamalar/DiscordPTB").unwrap(),
            "D:\\Uygulamalar\\DiscordPTB\\"
        );
    }
}
