use std::fs;
use std::path::PathBuf;

use pixelvoice_core::AppConfig;

pub fn config_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("PixelVoice")
    } else {
        PathBuf::from(".")
    }
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_or_create_config() -> AppConfig {
    let path = config_path();
    let mut cfg = if let Ok(raw) = fs::read_to_string(&path) {
        AppConfig::from_json_or_default(&raw).unwrap_or_default()
    } else {
        let default = AppConfig::default();
        let _ = save_config(&default);
        default
    };

    if cfg.api_key.trim().is_empty() {
        if let Ok(key) = std::env::var("GEMINI_API_KEY") {
            if !key.trim().is_empty() {
                cfg.api_key = key;
            }
        } else if let Ok(key) = std::env::var("OPENAI_API_KEY") {
            if !key.trim().is_empty() {
                cfg.api_key = key;
            }
        }
    }
    cfg
}

pub fn save_config(cfg: &AppConfig) -> std::io::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let pretty = serde_json::to_string_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    fs::write(config_path(), pretty)
}
