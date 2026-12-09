use bluer::{
    Adapter, AdapterEvent, Address, DiscoveryFilter, DiscoveryTransport, Session, Uuid, UuidExt,
};
use bthome::SensorReading;
use std::collections::HashMap;
use std::convert::Infallible;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;

use crate::config::BleConfig;
use crate::telemetry::TelemetryReport;

#[derive(Debug)]
pub enum BleError {
    Bluetooth(bluer::Error),
    Decode(bthome::DecodeError),
    DiscoveryStreamEnded,
    ChannelClosed,
}
impl From<bluer::Error> for BleError {
    fn from(error: bluer::Error) -> BleError {
        Self::Bluetooth(error)
    }
}
impl std::fmt::Display for BleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bluetooth(error) => write!(f, "Bluetooth error: {error}"),
            Self::Decode(error) => write!(f, "BTHome decode error: {error}"),
            Self::DiscoveryStreamEnded => {
                write!(f, "Bluetooth discovery stream ended unexpectedly")
            }
            Self::ChannelClosed => write!(f, "Telemetry channel closed"),
        }
    }
}
impl std::error::Error for BleError {}

pub async fn run_scanner(
    config: BleConfig,
    sender: mpsc::Sender<TelemetryReport>,
) -> Result<Infallible, BleError> {
    let (_session, adapter) = init_adapter(config.discovery_prefix.as_deref()).await?;
    eprintln!("BLE scanner started on adapter {}", adapter.name());
    let discovery_events = adapter.discover_devices_with_changes().await?;
    let mut discovery_events = std::pin::pin!(discovery_events);
    let mut stats_by_node: HashMap<Address, NodeStats> = HashMap::new();

    while let Some(event) = discovery_events.next().await {
        let AdapterEvent::DeviceAdded(address) = event else {
            continue;
        };
        let Some(node) = config.nodes.get(&address) else {
            continue;
        };
        let (rssi_dbm, reading) = match read_sensor_broadcast(&adapter, address).await {
            Ok(None) => {
                continue;
            }
            Ok(Some((rssi_dbm, reading))) => (rssi_dbm, reading),
            Err(error) => {
                eprintln!("Failed to inspect {} ({}): {}", node.id, address, error);
                continue;
            }
        };
        let stats = stats_by_node.entry(address).or_default();
        match stats.record_packet(
            Instant::now(),
            reading.packet_id(),
            config.burst_window,
            node.report_interval,
            node.silence_timeout,
        ) {
            PacketStatus::Duplicate => {
                continue;
            }
            PacketStatus::New => {
                let report = TelemetryReport {
                    node_id: node.id.clone(),
                    packet_id: reading.packet_id(),
                    temperature_celsius: reading.temperature_celsius(),
                    humidity_percent: reading.humidity_percent(),
                    pressure_hectopascal: reading.pressure_hectopascal(),
                    battery_volt: reading.battery_volt(),
                    rssi_dbm,
                    received_packets: stats.received_packets,
                    dropped_packets: stats.dropped_packets,
                };
                sender
                    .send(report)
                    .await
                    .map_err(|_| BleError::ChannelClosed)?;
            }
        }
    }
    Err(BleError::DiscoveryStreamEnded)
}

async fn read_sensor_broadcast(
    adapter: &Adapter,
    address: Address,
) -> Result<Option<(i16, SensorReading)>, BleError> {
    let device = adapter.device(address)?;
    let Some(rssi_dbm) = device.rssi().await? else {
        return Ok(None);
    };
    let Some(service_data) = device.service_data().await? else {
        return Ok(None);
    };
    let bthome_uuid = Uuid::from_u16(bthome::BTHOME_SERVICE_UUID);
    let Some(payload) = service_data.get(&bthome_uuid) else {
        return Ok(None);
    };
    let reading = SensorReading::decode_bthome_v2(payload).map_err(BleError::Decode)?;
    Ok(Some((rssi_dbm, reading)))
}

async fn init_adapter(discovery_prefix: Option<&str>) -> Result<(Session, Adapter), BleError> {
    let session = Session::new().await?;
    let adapter = session.default_adapter().await?;
    adapter.set_powered(true).await?;

    let filter = DiscoveryFilter {
        transport: DiscoveryTransport::Le,
        duplicate_data: true,
        pattern: discovery_prefix.map(str::to_string),
        ..Default::default()
    };
    adapter.set_discovery_filter(filter).await?;
    Ok((session, adapter))
}

#[derive(Debug, PartialEq, Eq)]
enum PacketStatus {
    New,
    Duplicate,
}

#[derive(Debug, Default)]
struct NodeStats {
    last_seen: Option<Instant>,
    last_packet_id: Option<u8>,
    received_packets: u64,
    dropped_packets: u64,
}
impl NodeStats {
    fn record_packet(
        &mut self,
        now: Instant,
        packet_id: Option<u8>,
        burst_window: Duration,
        report_interval: Duration,
        silence_timeout: Duration,
    ) -> PacketStatus {
        match (packet_id, self.last_packet_id, self.last_seen) {
            (Some(packet_id), Some(last_id), Some(last_seen)) => {
                let packet_step = packet_id.wrapping_sub(last_id);
                let elapsed = now.duration_since(last_seen);
                match packet_step {
                    0 if elapsed < silence_timeout => return PacketStatus::Duplicate,
                    0 | 1 => {}
                    step => {
                        let minimum_expected_elapsed = report_interval * u32::from(step);
                        if elapsed + burst_window > minimum_expected_elapsed
                            && elapsed < silence_timeout
                        {
                            self.dropped_packets += u64::from(step - 1);
                        }
                    }
                }
                self.received_packets += 1;
                self.last_packet_id = Some(packet_id);
                self.last_seen = Some(now);
                PacketStatus::New
            }
            (None, _, Some(last_seen)) if now.duration_since(last_seen) < burst_window => {
                PacketStatus::Duplicate
            }
            (packet_id, _, _) => {
                self.received_packets += 1;
                self.last_packet_id = packet_id;
                self.last_seen = Some(now);
                PacketStatus::New
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BURST_WINDOW: Duration = Duration::from_secs(2);
    const REPORT_INTERVAL: Duration = Duration::from_secs(90);
    const SILENCE_TIMEOUT: Duration = Duration::from_secs(540);

    #[test]
    fn filters_burst_duplicates_and_counts_drops_across_wrap() {
        let mut stats = NodeStats::default();
        let start = Instant::now();

        assert_eq!(
            stats.record_packet(
                start,
                Some(254),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT
            ),
            PacketStatus::New
        );
        assert_eq!(stats.received_packets, 1);
        assert_eq!(stats.dropped_packets, 0);

        // Same packet_id within the 2s burst window is ignored as a duplicate advertisement
        assert_eq!(
            stats.record_packet(
                start + Duration::from_millis(400),
                Some(254),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::Duplicate
        );
        assert_eq!(stats.received_packets, 1);

        // Next packet wraps 254 -> 0 after 180s (packet 255 was missed -> 1 dropped packet)
        assert_eq!(
            stats.record_packet(
                start + Duration::from_secs(180),
                Some(0),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::New
        );
        assert_eq!(stats.received_packets, 2);
        assert_eq!(stats.dropped_packets, 1);
    }

    #[test]
    fn ignores_stale_duplicate_before_silence_timeout() {
        let mut stats = NodeStats::default();
        let start = Instant::now();

        assert_eq!(
            stats.record_packet(
                start,
                Some(42),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT
            ),
            PacketStatus::New
        );
        assert_eq!(
            stats.record_packet(
                start + Duration::from_secs(30),
                Some(42),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::Duplicate
        );
        assert_eq!(stats.received_packets, 1);
        assert_eq!(stats.dropped_packets, 0);
    }

    #[test]
    fn accepts_same_packet_id_after_silence_timeout() {
        let mut stats = NodeStats::default();
        let start = Instant::now();

        assert_eq!(
            stats.record_packet(
                start,
                Some(42),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT
            ),
            PacketStatus::New
        );
        assert_eq!(
            stats.record_packet(
                start + Duration::from_secs(545),
                Some(42),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::New
        );
        assert_eq!(stats.received_packets, 2);
        assert_eq!(stats.dropped_packets, 0);
    }

    #[test]
    fn does_not_count_drops_after_silence_timeout() {
        let mut stats = NodeStats::default();
        let start = Instant::now();

        assert_eq!(
            stats.record_packet(
                start,
                Some(10),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT
            ),
            PacketStatus::New
        );
        assert_eq!(
            stats.record_packet(
                start + Duration::from_secs(630),
                Some(17),
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::New
        );
        assert_eq!(stats.received_packets, 2);
        assert_eq!(stats.dropped_packets, 0);
    }

    #[test]
    fn deduplicates_bursts_without_packet_id() {
        let mut stats = NodeStats::default();
        let start = Instant::now();

        assert_eq!(
            stats.record_packet(start, None, BURST_WINDOW, REPORT_INTERVAL, SILENCE_TIMEOUT),
            PacketStatus::New
        );
        assert_eq!(
            stats.record_packet(
                start + Duration::from_millis(500),
                None,
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::Duplicate
        );
        assert_eq!(
            stats.record_packet(
                start + Duration::from_secs(3),
                None,
                BURST_WINDOW,
                REPORT_INTERVAL,
                SILENCE_TIMEOUT,
            ),
            PacketStatus::New
        );
        assert_eq!(stats.received_packets, 2);
        assert_eq!(stats.dropped_packets, 0);
    }
}
