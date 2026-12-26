//! Account setup: the config file, its password source and how it is saved.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailConfig {
    #[serde(
        rename = "moonbeauty_email_address_1",
        alias = "email",
        alias = "address",
        alias = "user",
        alias = "username",
        alias = "gmail_address_himalaya"
    )]
    pub email: String,
    #[serde(
        rename = "moonbeauty_email_apppass_1",
        alias = "password",
        alias = "pass",
        alias = "code",
        alias = "app_password",
        alias = "gmail_code_himalaya"
    )]
    pub password: Option<String>,
    #[serde(rename = "moonbeauty_password_cmd_1", alias = "password_cmd", default)]
    pub password_cmd: Option<String>,
    #[serde(
        rename = "moonbeauty_imap_host_1",
        alias = "imap_host",
        alias = "imap",
        default = "default_imap"
    )]
    pub imap_host: String,
    #[serde(
        rename = "moonbeauty_imap_port_1",
        alias = "imap_port",
        default = "default_imap_port"
    )]
    pub imap_port: u16,
    #[serde(
        rename = "moonbeauty_smtp_host_1",
        alias = "smtp_host",
        alias = "smtp",
        default = "default_smtp"
    )]
    pub smtp_host: String,
    #[serde(
        rename = "moonbeauty_smtp_port_1",
        alias = "smtp_port",
        default = "default_smtp_port"
    )]
    pub smtp_port: u16,
    #[serde(rename = "moonbeauty_sops_key_1", alias = "sops_key", default)]
    pub sops_key: Option<String>,
}

fn default_imap() -> String {
    "imap.gmail.com".into()
}
fn default_imap_port() -> u16 {
    993
}
fn default_smtp() -> String {
    "smtp.gmail.com".into()
}
fn default_smtp_port() -> u16 {
    465
}

impl Default for EmailConfig {
    fn default() -> Self {
        Self {
            email: String::new(),
            password: None,
            password_cmd: None,
            imap_host: default_imap(),
            imap_port: default_imap_port(),
            smtp_host: default_smtp(),
            smtp_port: default_smtp_port(),
            sops_key: None,
        }
    }
}

pub fn config_path() -> PathBuf {
    crate::libraries::process::config_path("email.json")
}

pub fn resolve_password(cfg: &EmailConfig) -> String {
    let mut pass = String::new();
    if let Some(cmd) = &cfg.password_cmd {
        if let Ok(out) = std::process::Command::new("sh").args(["-c", cmd]).output() {
            pass = String::from_utf8_lossy(&out.stdout).trim().to_string();
        }
    }
    if pass.is_empty() {
        // Google shows app passwords in groups of four, so a pasted value
        // carries spaces. Only this pasted value is stripped. Command output
        // is trimmed and never changed, because a space can be part of a
        // real secret.
        pass = cfg.password.clone().unwrap_or_default().replace(' ', "");
    }
    pass.trim().to_string()
}

/// Gmail rejects a burst of parallel logins with a temporary auth error.
/// Limit how many login handshakes can run at the same time.
const MAX_CONCURRENT_LOGINS: usize = 2;
static LOGIN_SLOTS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();

pub(crate) async fn connect_and_login(
    host: &str,
    port: u16,
    user: &str,
    pass: &str,
) -> Result<async_imap::Session<async_native_tls::TlsStream<TcpStream>>, String> {
    if user.trim().is_empty() {
        return Err(
            "email address is not set; open the email overlay and connect an account".into(),
        );
    }
    if pass.is_empty() {
        return Err(
            "email password is not set; open the email overlay and connect an account".into(),
        );
    }
    let slots = LOGIN_SLOTS.get_or_init(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_LOGINS));
    let _slot = slots.acquire().await.map_err(|e| e.to_string())?;
    let tcp = TcpStream::connect((host, port))
        .await
        .map_err(|e| format!("TCP connect to {host}:{port}: {e}"))?;
    let tls = async_native_tls::TlsConnector::new();
    let tls_stream = tls
        .connect(host, tcp)
        .await
        .map_err(|e| format!("TLS handshake with {host}: {e}"))?;
    let mut client = async_imap::Client::new(tls_stream);
    match client.read_response().await {
        Some(Ok(_)) => {}
        Some(Err(e)) => return Err(format!("IMAP greeting: {e}")),
        None => return Err("IMAP server closed before greeting".into()),
    }
    client
        .login(user, pass)
        .await
        .map_err(|(e, _client)| e.to_string())
}

fn find_sops() -> String {
    crate::libraries::process::find_bin_with_home(
        "sops",
        &[
            "/run/current-system/sw/bin/sops",
            "/usr/bin/sops",
            "/usr/local/bin/sops",
        ],
    )
    .map(|p| p.to_string_lossy().into_owned())
    .unwrap_or_else(|| "sops".into())
}

pub fn save_config(cfg: &EmailConfig, use_sops: bool) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let enc_path = path.with_extension("enc.json");
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;

    if use_sops {
        // Write plaintext temp config in tmpfs with an unpredictable name before sops encrypts it.
        let tmp = crate::libraries::process::mbs_unique_tmp("mbs-email-plain", "json");
        crate::libraries::process::private_write_new(&tmp, json.as_bytes())
            .map_err(|e| e.to_string())?;

        let mut cmd = std::process::Command::new(find_sops());
        cmd.arg("--encrypt");

        let mut key_to_use = cfg.sops_key.clone();
        if key_to_use.is_none() || key_to_use.as_deref() == Some("") {
            let age_file = crate::libraries::process::home_dir().join(".config/sops/age/keys.txt");
            if let Ok(content) = std::fs::read_to_string(age_file) {
                for line in content.lines() {
                    if line.trim().starts_with("# public key:") {
                        key_to_use =
                            Some(line.trim().replace("# public key:", "").trim().to_string());
                        break;
                    }
                }
            }
        }

        if let Some(key) = key_to_use {
            let k = key.trim();
            if k.starts_with("age1") {
                cmd.arg("--age").arg(k);
            } else if k.contains("BEGIN PGP") {
                cmd.arg("--pgp").arg(k);
            } else if k.ends_with(".txt") || k.contains("/") {
                let home = crate::libraries::process::home_dir();
                let paths_to_try = vec![
                    std::path::PathBuf::from(k),
                    home.join(k),
                    home.join(".config/sops/age").join(k),
                ];
                let mut found_key = false;
                for p in paths_to_try {
                    if p.exists() {
                        if let Ok(content) = std::fs::read_to_string(&p) {
                            for line in content.lines() {
                                if line.trim().starts_with("# public key:") {
                                    cmd.arg("--age")
                                        .arg(line.trim().replace("# public key:", "").trim());
                                    found_key = true;
                                    break;
                                }
                            }
                            if !found_key && content.contains("AGE-SECRET-KEY-1") {
                                if let Ok(out) = std::process::Command::new("age-keygen")
                                    .arg("-y")
                                    .arg(&p)
                                    .output()
                                {
                                    if out.status.success() {
                                        let pk =
                                            String::from_utf8_lossy(&out.stdout).trim().to_string();
                                        if pk.starts_with("age1") {
                                            cmd.arg("--age").arg(&pk);
                                            found_key = true;
                                        }
                                    }
                                }
                            }
                            if !found_key {
                                for word in content.split_whitespace() {
                                    if word.starts_with("age1") {
                                        cmd.arg("--age").arg(word);
                                        found_key = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if found_key {
                        break;
                    }
                }
                if !found_key {
                    cmd.arg("--pgp").arg(k);
                }
            } else {
                cmd.arg("--pgp").arg(k);
            }
        }

        cmd.arg(&tmp);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run sops: {}", e))?;

        if out.status.success() {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&enc_path)
                .map_err(|e| e.to_string())?;
            // Force 0600 on the final encrypted file.
            let _ = chmod_private(&enc_path, false);
            f.write_all(&out.stdout).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(&tmp);
            if let Some(key) = &cfg.sops_key {
                if key.ends_with(".txt") || key.contains("/") {
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .mode(0o600)
                        .open(enc_path.with_extension("keypath"))
                    {
                        let _ = f.write_all(key.as_bytes());
                    }
                }
            }
            Ok(())
        } else {
            let _ = std::fs::remove_file(&tmp);
            Err(format!(
                "SOPS error: {}",
                String::from_utf8_lossy(&out.stderr)
            ))
        }
    } else {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| e.to_string())?;
        // Force 0600 on existing files (OpenOptions::mode() only applies on creation).
        let _ = chmod_private(&path, false);
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn config_exists() -> bool {
    let path = config_path();
    let enc_path = path.with_extension("enc.json");
    path.exists() || enc_path.exists()
}

/// Load the saved account and open a logged-in IMAP session.
pub(crate) async fn open_session(
) -> Result<async_imap::Session<async_native_tls::TlsStream<TcpStream>>, String> {
    let cfg = load_config();
    let pass = resolve_password(&cfg);
    connect_and_login(&cfg.imap_host, cfg.imap_port, &cfg.email, &pass).await
}

pub fn load_config() -> EmailConfig {
    ensure_secure_cache_tree();
    let path = config_path();
    let enc_path = path.with_extension("enc.json");

    let content = if path.exists() {
        std::fs::read_to_string(&path).ok()
    } else if enc_path.exists() {
        let mut cmd = std::process::Command::new(find_sops());
        let keypath_file = enc_path.with_extension("keypath");
        if let Ok(keypath) = std::fs::read_to_string(&keypath_file) {
            let k = keypath.trim();
            let mut final_path = k.to_string();
            if !std::path::Path::new(k).is_absolute() {
                let home = crate::libraries::process::home_dir();
                if home.join(k).exists() {
                    final_path = home.join(k).to_string_lossy().to_string();
                } else if home.join(".config/sops/age").join(k).exists() {
                    final_path = home
                        .join(".config/sops/age")
                        .join(k)
                        .to_string_lossy()
                        .to_string();
                }
            }
            cmd.env("SOPS_AGE_KEY_FILE", final_path);
        }
        cmd.arg("--decrypt").arg(&enc_path);
        let out = cmd.output().ok();
        out.and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).to_string())
            } else {
                None
            }
        })
    } else {
        None
    };

    if let Some(json) = content {
        if let Ok(cfg) = serde_json::from_str::<EmailConfig>(&json) {
            return cfg;
        }
    }

    // No config file: return empty defaults. Writing them here would create a
    // file that looks configured, and the app would then try to log in with
    // no address or password.
    EmailConfig::default()
}
