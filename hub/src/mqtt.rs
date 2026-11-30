use std::time::Duration;
use tokio::sync::mpsc;

use rumqttc::{AsyncClient, EventLoop, MqttOptions, QoS};

use crate::telemetry::TelemetryReport;

const CLIENT_ID: &str = "homepulse";
const BROKER_HOST: &str = "127.0.0.1";
const BROKER_PORT: u16 = 1883;
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const TOPIC_PREFIX: &str = "homepulse/sensors";

#[derive(Debug)]
pub enum MqttError {
    EventLoopDied(rumqttc::ClientError),
    SerializationFailed(serde_json::Error),
}
impl std::fmt::Display for MqttError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EventLoopDied(error) => write!(f, "Event loop error: {error}"),
            Self::SerializationFailed(error) => write!(f, "Serde error: {error}"),
        }
    }
}
impl std::error::Error for MqttError {}

pub async fn run_publisher(mut receiver: mpsc::Receiver<TelemetryReport>) -> Result<(), MqttError> {
    let (client, event_loop) = initialize_client();
    tokio::spawn(drive_event_loop(event_loop));

    while let Some(report) = receiver.recv().await {
        let topic = format!("{TOPIC_PREFIX}/{}", report.node_id);
        let payload = serde_json::to_vec(&report).map_err(MqttError::SerializationFailed)?;
        client
            .publish(topic, QoS::AtLeastOnce, false, payload)
            .await
            .map_err(MqttError::EventLoopDied)?;
    }
    Ok(())
}

fn initialize_client() -> (AsyncClient, EventLoop) {
    let mut options = MqttOptions::new(CLIENT_ID, BROKER_HOST, BROKER_PORT);
    options.set_keep_alive(Duration::from_secs(30));

    let (client, event_loop) = AsyncClient::new(options, 32);
    (client, event_loop)
}

async fn drive_event_loop(mut event_loop: EventLoop) {
    loop {
        match event_loop.poll().await {
            Ok(_event) => {}
            Err(rumqttc::ConnectionError::RequestsDone) => break,
            Err(error) => {
                eprintln!("MQTT connection error: {error}");
                tokio::time::sleep(RECONNECT_DELAY).await;
            }
        }
    }
}
