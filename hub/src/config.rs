use bluer::Address;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

pub const DEFAULT_CONFIG_PATH: &str = "/etc/homepulse/hub.toml";
pub const CONFIG_PATH_ENV: &str = "HOMEPULSE_CONFIG";
pub const MQTT_USERNAME_ENV: &str = "HOMEPULSE_MQTT_USER";
pub const MQTT_PASSWORD_ENV: &str = "HOMEPULSE_MQTT_PASSWORD";

#[derive(Debug)]
pub enum ConfigError {
    InvalidArgs(String),
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    Validation(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidArgs(msg) => write!(f, "Invalid CLI arguments: {msg}"),
            Self::Io { path, source } => {
                write!(f, "Failed to read config file {}: {source}", path.display())
            }
            Self::Parse { path, source } => {
                write!(
                    f,
                    "Failed to parse config file {}: {source}",
                    path.display()
                )
            }
            Self::Validation(msg) => write!(f, "Invalid configuration: {msg}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubConfig {
    pub mqtt: MqttConfig,
    pub ble: BleConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttConfig {
    pub host: String,
    pub port: u16,
    pub client_id: String,
    pub credentials: Option<MqttCredentials>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttCredentials {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BleConfig {
    pub discovery_prefix: Option<String>,
    pub burst_window: Duration,
    pub nodes: HashMap<Address, NodeConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeConfig {
    pub id: String,
    pub report_interval: Duration,
    pub silence_timeout: Duration,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHubConfig {
    #[serde(default)]
    mqtt: RawMqttConfig,
    #[serde(default)]
    ble: RawBleConfig,
    #[serde(default)]
    nodes: Vec<RawNodeConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMqttConfig {
    #[serde(default = "default_mqtt_host")]
    host: String,
    #[serde(default = "default_mqtt_port")]
    port: u16,
    #[serde(default = "default_mqtt_client_id")]
    client_id: String,
    username: Option<String>,
    password: Option<String>,
}

impl Default for RawMqttConfig {
    fn default() -> Self {
        Self {
            host: default_mqtt_host(),
            port: default_mqtt_port(),
            client_id: default_mqtt_client_id(),
            username: None,
            password: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBleConfig {
    discovery_prefix: Option<String>,
    #[serde(default = "default_burst_window_secs")]
    burst_window_secs: u64,
    #[serde(default = "default_report_interval_secs")]
    report_interval_secs: u64,
    #[serde(default = "default_silence_timeout_secs")]
    silence_timeout_secs: u64,
}

impl Default for RawBleConfig {
    fn default() -> Self {
        Self {
            discovery_prefix: None,
            burst_window_secs: default_burst_window_secs(),
            report_interval_secs: default_report_interval_secs(),
            silence_timeout_secs: default_silence_timeout_secs(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNodeConfig {
    mac: String,
    name: Option<String>,
    report_interval_secs: Option<u64>,
    silence_timeout_secs: Option<u64>,
}

fn default_mqtt_host() -> String {
    String::from("127.0.0.1")
}

fn default_mqtt_port() -> u16 {
    1883
}

fn default_mqtt_client_id() -> String {
    String::from("homepulse")
}

fn default_burst_window_secs() -> u64 {
    2
}

fn default_report_interval_secs() -> u64 {
    90
}

fn default_silence_timeout_secs() -> u64 {
    540
}

pub fn resolve_config_path(
    args: impl IntoIterator<Item = String>,
    env_override: Option<String>,
) -> Result<PathBuf, ConfigError> {
    let mut iter = args.into_iter().skip(1);
    let mut cli_path: Option<PathBuf> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--config" | "-c" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ConfigError::InvalidArgs(format!("missing path after {arg}")))?;
                if value.is_empty() {
                    return Err(ConfigError::InvalidArgs(String::from(
                        "config path must not be empty",
                    )));
                }
                cli_path = Some(PathBuf::from(value));
            }
            other => {
                return Err(ConfigError::InvalidArgs(format!(
                    "unexpected argument '{other}' (expected --config <path>)"
                )));
            }
        }
    }

    if let Some(path) = cli_path {
        return Ok(path);
    }
    if let Some(env_path) = env_override.filter(|s| !s.trim().is_empty()) {
        return Ok(PathBuf::from(env_path));
    }
    Ok(PathBuf::from(DEFAULT_CONFIG_PATH))
}

impl HubConfig {
    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let content = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let raw: RawHubConfig = toml::from_str(&content).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_raw(raw)
    }

    pub fn with_mqtt_env_credentials(
        mut self,
        env_username: Option<String>,
        env_password: Option<String>,
    ) -> Result<Self, ConfigError> {
        let file_username = self.mqtt.credentials.as_ref().map(|c| c.username.clone());
        let file_password = self.mqtt.credentials.as_ref().map(|c| c.password.clone());
        self.mqtt.credentials = resolve_mqtt_credentials(
            env_username.or(file_username),
            env_password.or(file_password),
        )?;
        Ok(self)
    }

    fn from_raw(raw: RawHubConfig) -> Result<Self, ConfigError> {
        if raw.mqtt.host.trim().is_empty() {
            return Err(ConfigError::Validation(String::from(
                "mqtt.host must not be empty",
            )));
        }
        if raw.mqtt.port == 0 {
            return Err(ConfigError::Validation(String::from(
                "mqtt.port must be greater than 0",
            )));
        }
        if raw.mqtt.client_id.trim().is_empty() {
            return Err(ConfigError::Validation(String::from(
                "mqtt.client_id must not be empty",
            )));
        }
        if raw.ble.burst_window_secs == 0 {
            return Err(ConfigError::Validation(String::from(
                "ble.burst_window_secs must be greater than 0",
            )));
        }
        if raw.ble.report_interval_secs == 0 {
            return Err(ConfigError::Validation(String::from(
                "ble.report_interval_secs must be greater than 0",
            )));
        }
        if raw.ble.silence_timeout_secs == 0 {
            return Err(ConfigError::Validation(String::from(
                "ble.silence_timeout_secs must be greater than 0",
            )));
        }
        if raw.nodes.is_empty() {
            return Err(ConfigError::Validation(String::from(
                "at least one [[nodes]] entry must be configured",
            )));
        }

        let discovery_prefix = raw
            .ble
            .discovery_prefix
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());

        let mut nodes = HashMap::with_capacity(raw.nodes.len());
        for raw_node in raw.nodes {
            let address = Address::from_str(raw_node.mac.trim()).map_err(|_| {
                ConfigError::Validation(format!("invalid BLE MAC address '{}'", raw_node.mac))
            })?;

            let id = match raw_node.name {
                Some(name) => {
                    let trimmed = name.trim();
                    validate_node_name(trimmed)?;
                    trimmed.to_string()
                }
                None => address.to_string(),
            };

            let report_interval_secs = raw_node
                .report_interval_secs
                .unwrap_or(raw.ble.report_interval_secs);
            let silence_timeout_secs = raw_node
                .silence_timeout_secs
                .unwrap_or(raw.ble.silence_timeout_secs);

            if report_interval_secs == 0 {
                return Err(ConfigError::Validation(format!(
                    "node '{id}' report_interval_secs must be greater than 0"
                )));
            }
            if silence_timeout_secs == 0 {
                return Err(ConfigError::Validation(format!(
                    "node '{id}' silence_timeout_secs must be greater than 0"
                )));
            }

            if nodes
                .insert(
                    address,
                    NodeConfig {
                        id,
                        report_interval: Duration::from_secs(report_interval_secs),
                        silence_timeout: Duration::from_secs(silence_timeout_secs),
                    },
                )
                .is_some()
            {
                return Err(ConfigError::Validation(format!(
                    "duplicate node MAC address '{address}'"
                )));
            }
        }

        let credentials = resolve_mqtt_credentials(raw.mqtt.username, raw.mqtt.password)?;

        Ok(Self {
            mqtt: MqttConfig {
                host: raw.mqtt.host,
                port: raw.mqtt.port,
                client_id: raw.mqtt.client_id,
                credentials,
            },
            ble: BleConfig {
                discovery_prefix,
                burst_window: Duration::from_secs(raw.ble.burst_window_secs),
                nodes,
            },
        })
    }
}

fn resolve_mqtt_credentials(
    username: Option<String>,
    password: Option<String>,
) -> Result<Option<MqttCredentials>, ConfigError> {
    let username = username.filter(|u| !u.trim().is_empty());
    let password = password.filter(|p| !p.is_empty());

    match (username, password) {
        (Some(username), Some(password)) => Ok(Some(MqttCredentials {
            username: username.trim().to_string(),
            password,
        })),
        (None, None) => Ok(None),
        (Some(_), None) => Err(ConfigError::Validation(String::from(
            "mqtt password must be set when mqtt username is configured",
        ))),
        (None, Some(_)) => Err(ConfigError::Validation(String::from(
            "mqtt username must be set when mqtt password is configured",
        ))),
    }
}

fn validate_node_name(name: &str) -> Result<(), ConfigError> {
    if name.is_empty() {
        return Err(ConfigError::Validation(String::from(
            "node name must not be empty",
        )));
    }
    if name
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '/' | '+' | '#'))
    {
        return Err(ConfigError::Validation(format!(
            "node name '{name}' must not contain whitespace or MQTT topic characters ('/', '+', '#')"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_shipped_config() {
        let raw: RawHubConfig =
            toml::from_str(include_str!("../config/hub.toml")).expect("shipped config parses");
        let config = HubConfig::from_raw(raw).expect("shipped config validates");

        assert_eq!(config.mqtt.host, "127.0.0.1");
        assert_eq!(config.mqtt.port, 1883);
        assert_eq!(config.mqtt.client_id, "homepulse");
        assert_eq!(config.ble.discovery_prefix.as_deref(), Some("CA:FF:00:"));
        assert_eq!(config.ble.burst_window, Duration::from_secs(2));

        let addr = Address::new([0xCA, 0xFF, 0x00, 0x00, 0x00, 0x01]);
        let node = config.ble.nodes.get(&addr).expect("balcony node present");
        assert_eq!(node.id, "balcony");
        assert_eq!(node.report_interval, Duration::from_secs(90));
        assert_eq!(node.silence_timeout, Duration::from_secs(540));
    }

    #[test]
    fn supports_multiple_nodes_fallback_mac_and_overrides() {
        let toml_str = r#"
            [ble]
            discovery_prefix = ""

            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            name = "balcony"
            report_interval_secs = 60

            [[nodes]]
            mac = "AA:BB:CC:DD:EE:FF"
            silence_timeout_secs = 1200
        "#;
        let raw: RawHubConfig = toml::from_str(toml_str).unwrap();
        let config = HubConfig::from_raw(raw).unwrap();

        assert_eq!(config.ble.discovery_prefix, None);
        assert_eq!(config.ble.nodes.len(), 2);

        let balcony = &config.ble.nodes[&Address::new([0xCA, 0xFF, 0x00, 0x00, 0x00, 0x01])];
        assert_eq!(balcony.id, "balcony");
        assert_eq!(balcony.report_interval, Duration::from_secs(60));
        assert_eq!(balcony.silence_timeout, Duration::from_secs(540));

        let unnamed = &config.ble.nodes[&Address::new([0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF])];
        assert_eq!(unnamed.id, "AA:BB:CC:DD:EE:FF");
        assert_eq!(unnamed.report_interval, Duration::from_secs(90));
        assert_eq!(unnamed.silence_timeout, Duration::from_secs(1200));
    }

    #[test]
    fn rejects_empty_nodes_duplicate_mac_and_bad_name() {
        let no_nodes: RawHubConfig = toml::from_str("[mqtt]\nport = 1883\n").unwrap();
        assert!(HubConfig::from_raw(no_nodes).is_err());

        let dup_mac: RawHubConfig = toml::from_str(
            r#"
            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            name = "a"
            [[nodes]]
            mac = "ca:ff:00:00:00:01"
            name = "b"
            "#,
        )
        .unwrap();
        assert!(HubConfig::from_raw(dup_mac).is_err());

        let bad_name: RawHubConfig = toml::from_str(
            r#"
            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            name = "living/room"
            "#,
        )
        .unwrap();
        assert!(HubConfig::from_raw(bad_name).is_err());
    }

    #[test]
    fn resolves_config_path_priority() {
        assert_eq!(
            resolve_config_path(
                vec![
                    "homepulse-hub".into(),
                    "--config".into(),
                    "/tmp/a.toml".into()
                ],
                Some("/tmp/env.toml".into()),
            )
            .unwrap(),
            PathBuf::from("/tmp/a.toml")
        );
        assert_eq!(
            resolve_config_path(vec!["homepulse-hub".into()], Some("/tmp/env.toml".into()))
                .unwrap(),
            PathBuf::from("/tmp/env.toml")
        );
        assert_eq!(
            resolve_config_path(vec!["homepulse-hub".into()], None).unwrap(),
            PathBuf::from(DEFAULT_CONFIG_PATH)
        );
    }

    #[test]
    fn parses_mqtt_credentials_and_env_overrides() {
        let toml_str = r#"
            [mqtt]
            username = "hub"
            password = "secret"

            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            name = "balcony"
        "#;
        let raw: RawHubConfig = toml::from_str(toml_str).unwrap();
        let config = HubConfig::from_raw(raw).unwrap();
        assert_eq!(
            config.mqtt.credentials,
            Some(MqttCredentials {
                username: String::from("hub"),
                password: String::from("secret"),
            })
        );

        let overridden = config
            .with_mqtt_env_credentials(Some(String::from("env-hub")), Some(String::from("env-pw")))
            .unwrap();
        assert_eq!(
            overridden.mqtt.credentials,
            Some(MqttCredentials {
                username: String::from("env-hub"),
                password: String::from("env-pw"),
            })
        );
    }

    #[test]
    fn rejects_partial_mqtt_credentials() {
        let only_user: RawHubConfig = toml::from_str(
            r#"
            [mqtt]
            username = "hub"

            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            "#,
        )
        .unwrap();
        assert!(HubConfig::from_raw(only_user).is_err());

        let only_pass: RawHubConfig = toml::from_str(
            r#"
            [mqtt]
            password = "secret"

            [[nodes]]
            mac = "CA:FF:00:00:00:01"
            "#,
        )
        .unwrap();
        assert!(HubConfig::from_raw(only_pass).is_err());
    }
}
