use serde::{Deserialize, Serialize};
use std::env;

/// Application configuration that can be loaded from YAML and overridden by environment variables
#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct AppConfig {
    pub persistence: PersistenceSettings,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PersistenceSettings {
    /// Enable/disable database persistence
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// Auto-save interval in seconds
    #[serde(default = "default_auto_save_interval")]
    pub auto_save_interval: u64,

    /// Shutdown timeout in seconds
    #[serde(default = "default_shutdown_timeout")]
    pub shutdown_timeout: u64,

    /// Enable write coalescing to batch database operations
    #[serde(default = "default_true")]
    pub write_coalescing: bool,

    /// Write coalescing delay in milliseconds
    #[serde(default = "default_coalescing_delay")]
    pub coalescing_delay_ms: u64,
}

fn default_true() -> bool {
    true
}
fn default_auto_save_interval() -> u64 {
    30
}
fn default_shutdown_timeout() -> u64 {
    10
}
fn default_coalescing_delay() -> u64 {
    1000
}

impl Default for PersistenceSettings {
    fn default() -> Self {
        Self {
            enabled: default_true(),
            auto_save_interval: default_auto_save_interval(),
            shutdown_timeout: default_shutdown_timeout(),
            write_coalescing: default_true(),
            coalescing_delay_ms: default_coalescing_delay(),
        }
    }
}

impl AppConfig {
    /// Load configuration from YAML file and override with environment variables
    pub fn load_from_file_and_env(
        file_path: Option<&str>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut config = if let Some(path) = file_path {
            // Try to load from YAML file
            match std::fs::read_to_string(path) {
                Ok(content) => serde_yaml::from_str::<AppConfig>(&content)?,
                Err(_) => {
                    log::warn!("Could not read config file {}, using defaults", path);
                    AppConfig::default()
                }
            }
        } else {
            AppConfig::default()
        };

        // Override with environment variables using GWAR prefix
        config.apply_env_overrides(|key| env::var(key).ok());

        Ok(config)
    }

    /// Load configuration only from environment variables
    pub fn load_from_env() -> Self {
        let mut config = AppConfig::default();
        config.apply_env_overrides(|key| env::var(key).ok());
        config
    }

    /// Apply environment variable overrides with GWAR prefix
    fn apply_env_overrides(&mut self, lookup: impl Fn(&str) -> Option<String>) {
        if let Some(enabled) = lookup("GWAR_PERSISTENCE_ENABLED").and_then(|val| val.parse().ok()) {
            self.persistence.enabled = enabled;
        }

        if let Some(interval) =
            lookup("GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL").and_then(|val| val.parse().ok())
        {
            self.persistence.auto_save_interval = interval;
        }

        if let Some(timeout) =
            lookup("GWAR_PERSISTENCE_SHUTDOWN_TIMEOUT").and_then(|val| val.parse().ok())
        {
            self.persistence.shutdown_timeout = timeout;
        }

        if let Some(coalescing) =
            lookup("GWAR_PERSISTENCE_WRITE_COALESCING").and_then(|val| val.parse().ok())
        {
            self.persistence.write_coalescing = coalescing;
        }

        if let Some(delay) =
            lookup("GWAR_PERSISTENCE_COALESCING_DELAY_MS").and_then(|val| val.parse().ok())
        {
            self.persistence.coalescing_delay_ms = delay;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AppConfig::default();
        assert!(config.persistence.enabled);
        assert_eq!(config.persistence.auto_save_interval, 30);
        assert_eq!(config.persistence.shutdown_timeout, 10);
        assert!(config.persistence.write_coalescing);
        assert_eq!(config.persistence.coalescing_delay_ms, 1000);
    }

    #[test]
    fn test_env_overrides() {
        let mut config = AppConfig::default();
        config.apply_env_overrides(|key| {
            let value = match key {
                "GWAR_PERSISTENCE_ENABLED" => "false",
                "GWAR_PERSISTENCE_AUTO_SAVE_INTERVAL" => "60",
                "GWAR_PERSISTENCE_SHUTDOWN_TIMEOUT" => "20",
                "GWAR_PERSISTENCE_WRITE_COALESCING" => "false",
                "GWAR_PERSISTENCE_COALESCING_DELAY_MS" => "2000",
                _ => return None,
            };
            Some(value.to_owned())
        });

        assert!(!config.persistence.enabled);
        assert_eq!(config.persistence.auto_save_interval, 60);
        assert_eq!(config.persistence.shutdown_timeout, 20);
        assert!(!config.persistence.write_coalescing);
        assert_eq!(config.persistence.coalescing_delay_ms, 2000);
    }

    #[test]
    fn test_yaml_config() {
        let yaml_content = r#"
persistence:
  enabled: false
  auto_save_interval: 45
  shutdown_timeout: 15
  write_coalescing: false
  coalescing_delay_ms: 500
"#;

        let config: AppConfig = serde_yaml::from_str(yaml_content).unwrap();
        assert!(!config.persistence.enabled);
        assert_eq!(config.persistence.auto_save_interval, 45);
        assert_eq!(config.persistence.shutdown_timeout, 15);
        assert!(!config.persistence.write_coalescing);
        assert_eq!(config.persistence.coalescing_delay_ms, 500);
    }
}
