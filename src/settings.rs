use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Ru,
    #[serde(rename = "zh_CN")]
    ZhCn,
    Es,
    Fr,
    De,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub language: Language,
    /// `"auto"` or an interface name such as `"wlp3s0"`. The manual choice is
    /// useful when a machine has several physical or virtual adapters.
    pub network_interface: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            language: Language::System,
            network_interface: "auto".to_string(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = paths::settings_path();
        match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(settings) => settings,
                Err(error) => {
                    eprintln!("transmitter: cannot parse {}: {error}", path.display());
                    Self::default()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                eprintln!("transmitter: cannot read {}: {error}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) -> io::Result<()> {
        paths::ensure_data_dir()?;
        let text = toml::to_string_pretty(self)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        paths::write_private(&paths::settings_path(), text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let settings: Settings = toml::from_str("").unwrap();
        assert_eq!(settings.appearance, Appearance::System);
        assert_eq!(settings.language, Language::System);
        assert_eq!(settings.network_interface, "auto");
    }

    #[test]
    fn config_roundtrip() {
        let settings = Settings {
            appearance: Appearance::Dark,
            language: Language::Fr,
            network_interface: "wlp3s0".to_string(),
        };
        let text = toml::to_string(&settings).unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.appearance, Appearance::Dark);
        assert_eq!(parsed.language, Language::Fr);
        assert_eq!(parsed.network_interface, "wlp3s0");
    }

    #[test]
    fn language_codes_roundtrip() {
        for (code, language) in [
            ("en", Language::En),
            ("ru", Language::Ru),
            ("zh_CN", Language::ZhCn),
            ("es", Language::Es),
            ("fr", Language::Fr),
            ("de", Language::De),
            ("system", Language::System),
        ] {
            let parsed: Settings = toml::from_str(&format!("language = \"{code}\"")).unwrap();
            assert_eq!(parsed.language, language);
            let text = toml::to_string(&Settings {
                language,
                ..Default::default()
            })
            .unwrap();
            assert!(text.contains(&format!("language = \"{code}\"")), "{text}");
        }
    }
}
