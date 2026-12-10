use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use rumqttc::{AsyncClient, Event, EventLoop, LastWill, MqttOptions, Outgoing, QoS};

use crate::config::MqttConfig;
use crate::telemetry::{HubLifecycleEvent, LifecycleState, TelemetryReport};

const KEEP_ALIVE: Duration = Duration::from_secs(30);
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const SENSOR_TOPIC_PREFIX: &str = "homepulse/sensors";
const LIFECYCLE_TOPIC: &str = "homepulse/hub/lifecycle";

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

pub struct MqttPublisher {
    client: AsyncClient,
    event_loop_task: JoinHandle<()>,
}

impl MqttPublisher {
    pub fn connect(config: &MqttConfig) -> Result<Self, MqttError> {
        let crashed_event =
            HubLifecycleEvent::new(LifecycleState::Crashed, "unexpected_mqtt_disconnect");
        let will_payload =
            serde_json::to_vec(&crashed_event).map_err(MqttError::SerializationFailed)?;
        let last_will = LastWill::new(LIFECYCLE_TOPIC, will_payload, QoS::AtLeastOnce, false);

        let mut options = MqttOptions::new(&config.client_id, &config.host, config.port);
        options.set_keep_alive(KEEP_ALIVE);
        options.set_last_will(last_will);
        if let Some(credentials) = &config.credentials {
            options.set_credentials(&credentials.username, &credentials.password);
        }

        let (client, event_loop) = AsyncClient::new(options, 32);
        let event_loop_task = tokio::spawn(drive_event_loop(event_loop));

        Ok(Self {
            client,
            event_loop_task,
        })
    }

    pub async fn publish_lifecycle(&self, event: &HubLifecycleEvent) -> Result<(), MqttError> {
        let payload = serde_json::to_vec(event).map_err(MqttError::SerializationFailed)?;
        self.client
            .publish(LIFECYCLE_TOPIC, QoS::AtLeastOnce, false, payload)
            .await
            .map_err(MqttError::EventLoopDied)
    }

    pub async fn publish_reports(
        &self,
        receiver: &mut mpsc::Receiver<TelemetryReport>,
    ) -> Result<(), MqttError> {
        while let Some(report) = receiver.recv().await {
            let topic = format!("{SENSOR_TOPIC_PREFIX}/{}", report.node_id);
            let payload = serde_json::to_vec(&report).map_err(MqttError::SerializationFailed)?;
            self.client
                .publish(topic, QoS::AtLeastOnce, true, payload)
                .await
                .map_err(MqttError::EventLoopDied)?;
        }
        Ok(())
    }

    pub async fn shutdown(self, reason: impl Into<String>) {
        let Self {
            client,
            mut event_loop_task,
        } = self;

        let stopped_event = HubLifecycleEvent::new(LifecycleState::Stopped, reason);
        if let Ok(payload) = serde_json::to_vec(&stopped_event)
            && let Err(error) = client
                .publish(LIFECYCLE_TOPIC, QoS::AtLeastOnce, false, payload)
                .await
        {
            eprintln!("Failed to queue MQTT shutdown event: {error}");
        }

        if let Err(error) = client.disconnect().await {
            eprintln!("Failed to queue MQTT disconnect: {error}");
        }
        drop(client);

        if tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut event_loop_task)
            .await
            .is_err()
        {
            event_loop_task.abort();
            eprintln!("Timed out waiting for MQTT shutdown flush");
        }
    }
}

async fn drive_event_loop(mut event_loop: EventLoop) {
    loop {
        match event_loop.poll().await {
            Ok(Event::Outgoing(Outgoing::Disconnect)) => break,
            Ok(_event) => {}
            Err(rumqttc::ConnectionError::RequestsDone) => break,
            Err(error) => {
                eprintln!("MQTT connection error: {error}");
                tokio::time::sleep(RECONNECT_DELAY).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn registers_last_will_and_flushes_stopped_event_before_disconnect() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral port should bind");
        let port = listener.local_addr().expect("local addr").port();

        let broker = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("client should connect");
            let mut buffer = vec![0_u8; 2048];

            // 1. Read CONNECT packet and send CONNACK (0x20, len 2, flags 0, rc 0)
            let connect_len = socket.read(&mut buffer).await.expect("read CONNECT");
            let connect_bytes = buffer[..connect_len].to_vec();
            socket
                .write_all(&[0x20, 0x02, 0x00, 0x00])
                .await
                .expect("write CONNACK");

            // 2. Read stream of PUBLISH + DISCONNECT bytes until DISCONNECT (0xE0, 0x00)
            let mut stream_bytes = Vec::new();
            loop {
                let n = socket.read(&mut buffer).await.expect("read MQTT packet");
                if n == 0 {
                    break;
                }
                stream_bytes.extend_from_slice(&buffer[..n]);
                if stream_bytes.ends_with(&[0xE0, 0x00]) {
                    break;
                }
            }
            (connect_bytes, stream_bytes)
        });

        let config = MqttConfig {
            host: String::from("127.0.0.1"),
            port,
            client_id: String::from("homepulse"),
            credentials: None,
        };
        let publisher = MqttPublisher::connect(&config).expect("publisher init");
        publisher
            .publish_lifecycle(&HubLifecycleEvent::new(
                LifecycleState::Started,
                "process_boot",
            ))
            .await
            .expect("publish started");
        publisher.shutdown("sigterm").await;

        let (connect_bytes, stream_bytes) = broker.await.expect("mock broker finished");
        let connect_text = String::from_utf8_lossy(&connect_bytes);
        let stream_text = String::from_utf8_lossy(&stream_bytes);

        assert!(connect_text.contains("\"event\":\"crashed\""));
        assert!(connect_text.contains("unexpected_mqtt_disconnect"));
        assert!(stream_text.contains("\"event\":\"started\""));
        assert!(stream_text.contains("\"event\":\"stopped\""));
        assert!(stream_text.contains("\"reason\":\"sigterm\""));
        assert!(stream_bytes.ends_with(&[0xE0, 0x00]));
    }

    #[tokio::test]
    async fn sends_username_and_password_in_connect_packet() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral port should bind");
        let port = listener.local_addr().expect("local addr").port();

        let broker = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("client should connect");
            let mut buffer = vec![0_u8; 2048];
            let connect_len = socket.read(&mut buffer).await.expect("read CONNECT");
            let connect_bytes = buffer[..connect_len].to_vec();
            socket
                .write_all(&[0x20, 0x02, 0x00, 0x00])
                .await
                .expect("write CONNACK");
            connect_bytes
        });

        let config = MqttConfig {
            host: String::from("127.0.0.1"),
            port,
            client_id: String::from("homepulse"),
            credentials: Some(crate::config::MqttCredentials {
                username: String::from("hub-user"),
                password: String::from("hub-pass"),
            }),
        };
        let publisher = MqttPublisher::connect(&config).expect("publisher init");
        publisher.shutdown("test").await;

        let connect_bytes = broker.await.expect("mock broker finished");
        let connect_text = String::from_utf8_lossy(&connect_bytes);

        assert!(connect_text.contains("hub-user"));
        assert!(connect_text.contains("hub-pass"));
    }

    #[tokio::test]
    async fn publishes_sensor_reports_with_retain_flag_set() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral port should bind");
        let port = listener.local_addr().expect("local addr").port();

        let broker = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("client should connect");
            let mut buffer = vec![0_u8; 2048];
            let _ = socket.read(&mut buffer).await.expect("read CONNECT");
            socket
                .write_all(&[0x20, 0x02, 0x00, 0x00])
                .await
                .expect("write CONNACK");

            let publish_len = socket.read(&mut buffer).await.expect("read PUBLISH");
            buffer[..publish_len].to_vec()
        });

        let config = MqttConfig {
            host: String::from("127.0.0.1"),
            port,
            client_id: String::from("homepulse"),
            credentials: None,
        };
        let publisher = MqttPublisher::connect(&config).expect("publisher init");

        let (tx, mut rx) = mpsc::channel(4);
        tx.send(TelemetryReport {
            node_id: String::from("balcony"),
            packet_id: Some(1),
            temperature_celsius: Some(20.5),
            humidity_percent: Some(50.0),
            pressure_hectopascal: Some(1013.0),
            battery_volt: Some(3.95),
            rssi_dbm: -60,
            received_packets: 1,
            dropped_packets: 0,
        })
        .await
        .expect("send report");
        drop(tx);

        publisher
            .publish_reports(&mut rx)
            .await
            .expect("publish reports");

        let publish_bytes = broker.await.expect("mock broker finished");
        assert!(!publish_bytes.is_empty());
        assert_eq!(publish_bytes[0] & 0xF0, 0x30);
        assert_eq!(publish_bytes[0] & 0x01, 0x01);
        assert!(String::from_utf8_lossy(&publish_bytes).contains("homepulse/sensors/balcony"));
    }
}
