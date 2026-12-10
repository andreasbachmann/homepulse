use std::process::ExitCode;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

use crate::ble::run_scanner;
use crate::config::{
    CONFIG_PATH_ENV, HubConfig, MQTT_PASSWORD_ENV, MQTT_USERNAME_ENV, resolve_config_path,
};
use crate::mqtt::MqttPublisher;
use crate::telemetry::{HubLifecycleEvent, LifecycleState};

mod ble;
mod config;
mod mqtt;
mod telemetry;

#[tokio::main]
async fn main() -> ExitCode {
    eprintln!("Starting homepulse-hub v{}", env!("CARGO_PKG_VERSION"));

    let config_path =
        match resolve_config_path(std::env::args(), std::env::var(CONFIG_PATH_ENV).ok()) {
            Ok(path) => path,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };

    let config = match HubConfig::load_from_path(&config_path).and_then(|cfg| {
        cfg.with_mqtt_env_credentials(
            std::env::var(MQTT_USERNAME_ENV).ok(),
            std::env::var(MQTT_PASSWORD_ENV).ok(),
        )
    }) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "Loaded config from {} ({} configured node(s))",
        config_path.display(),
        config.ble.nodes.len()
    );

    let publisher = match MqttPublisher::connect(&config.mqtt) {
        Ok(publisher) => publisher,
        Err(error) => {
            eprintln!("Failed to initialize MQTT publisher: {error}");
            return ExitCode::FAILURE;
        }
    };

    let started_event = HubLifecycleEvent::new(LifecycleState::Started, "process_boot");
    if let Err(error) = publisher.publish_lifecycle(&started_event).await {
        eprintln!("Failed to queue startup lifecycle event: {error}");
        return ExitCode::FAILURE;
    }

    let (sender, mut receiver) = mpsc::channel(32);

    let (exit_code, stop_reason) = tokio::select! {
        result = run_scanner(config.ble, sender) => {
            let Err(error) = result;
            let reason = error.to_string();
            eprintln!("BLE scanner error: {reason}");
            (ExitCode::FAILURE, reason)
        }
        result = publisher.publish_reports(&mut receiver) => {
            match result {
                Ok(()) => {
                    let reason = String::from("Telemetry channel closed unexpectedly");
                    eprintln!("{reason}");
                    (ExitCode::FAILURE, reason)
                }
                Err(error) => {
                    let reason = format!("MQTT publisher error: {error}");
                    eprintln!("{reason}");
                    (ExitCode::FAILURE, reason)
                }
            }
        }
        signal_result = wait_for_shutdown_signal() => {
            match signal_result {
                Ok(signal_name) => {
                    eprintln!("Received {signal_name}, shutting down cleanly");
                    (ExitCode::SUCCESS, signal_name.to_string())
                }
                Err(error) => {
                    let reason = format!("Signal handler error: {error}");
                    eprintln!("{reason}");
                    (ExitCode::FAILURE, reason)
                }
            }
        }
    };

    publisher.shutdown(stop_reason).await;
    exit_code
}

async fn wait_for_shutdown_signal() -> std::io::Result<&'static str> {
    let mut sigterm = signal(SignalKind::terminate())?;
    let mut sigint = signal(SignalKind::interrupt())?;

    tokio::select! {
        _ = sigterm.recv() => Ok("sigterm"),
        _ = sigint.recv() => Ok("sigint"),
    }
}
