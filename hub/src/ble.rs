use bluer::{Adapter, AdapterEvent, Address, DiscoveryFilter, DiscoveryTransport, Session, Uuid, UuidExt};
use bthome::SensorReading;
use tokio_stream::StreamExt;
use std::collections::HashMap;

const SENSOR_NODE_ADDRESS: [u8; 6] = [0xCA, 0xFF, 0x00, 0x00, 0x00, 0x01];

#[derive(Debug)]
pub enum BleError {
    Bluetooth(bluer::Error),
    Decode(bthome::DecodeError),
}
impl From<bluer::Error> for BleError {
    fn from(error: bluer::Error) -> BleError {
        Self::Bluetooth(error)
    }
}

#[derive(Debug, Default)]
pub struct NodeStats {
    last_packet_id: Option<u8>,
    received_packets: u64,
    dropped_packets: u64,
}
impl NodeStats {
    pub fn new() -> Self {
        Self {
            last_packet_id: None,
            received_packets: 0,
            dropped_packets: 0,
        }
    }

    pub fn record_packet(&mut self, packet_id: u8) -> bool {
        match self.last_packet_id {
            None => {
                self.last_packet_id = Some(packet_id);
                self.received_packets = 1;
                true
            },
            Some(last_id) => {
                let packet_step = packet_id.wrapping_sub(last_id);

                if packet_step == 0 { return false }
                else if packet_step > 1 { self.dropped_packets += u64::from(packet_step - 1); }
                self.received_packets += 1;
                self.last_packet_id = Some(packet_id);
                true
            },
        }
    }
}

pub async fn run_scanner() -> Result<(), BleError> {
    let (_session, adapter) = init_adapter().await?;
    let discovery_events = adapter.discover_devices_with_changes().await?;
    let mut discovery_events = std::pin::pin!(discovery_events);
    let mut stats_by_node: HashMap<Address, NodeStats> = HashMap::new();

    while let Some(event) = discovery_events.next().await {
        let AdapterEvent::DeviceAdded(address) = event else { continue; };
        if address != Address::new(SENSOR_NODE_ADDRESS) { continue; };
        let (rssi, reading) = match read_sensor_broadcast(&adapter, address).await {
            Ok(None) => { continue; },
            Ok(Some((rssi, reading))) => { (rssi, reading) },
            Err(error) => {
                eprintln!("Failed to inspect {}: {:?}", address, error);
                continue;
            }
        };
        let stats = stats_by_node.entry(address).or_default();
        if !stats.record_packet(reading.packet_id()) {
            continue;
        }
        println!("{reading:?}\n{rssi:?}\n{stats:?}");
    }
    Ok(())
}

async fn read_sensor_broadcast(
    adapter: &Adapter,
    address: Address,
) -> Result<Option<(i16, SensorReading)>, BleError> {
    let device = adapter.device(address)?;
    let Some(rssi) = device.rssi().await? else { return Ok(None) };
    let Some(service_data) = device.service_data().await? else {return Ok(None) };
    let bthome_uuid = Uuid::from_u16(bthome::BTHOME_SERVICE_UUID);
    let Some(payload) = service_data.get(&bthome_uuid) else {
        return Ok(None);
    };
    let reading = SensorReading::decode_bthome_v2(payload).map_err(BleError::Decode)?;
    Ok(Some((rssi, reading)))
}

async fn init_adapter() -> Result<(Session, Adapter), BleError> {
    let session = Session::new().await?;
    let adapter = session.default_adapter().await?;
    adapter.set_powered(true).await?;

    let filter = DiscoveryFilter {
        transport: DiscoveryTransport::Le,
        duplicate_data: true,
        pattern: Some(String::from("CA:FF:00:")),
        ..Default::default()
    };
    adapter.set_discovery_filter(filter).await?;
    Ok((session, adapter))
}