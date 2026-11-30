use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct TelemetryReport {
    pub node_id: String,
    pub packet_id: u8,
    pub temperature_celsius: f32,
    pub humidity_percent: f32,
    pub pressure_hectopascal: f32,
    pub battery_volt: f32,
    pub rssi_dbm: i16,
    pub received_packets: u64,
    pub dropped_packets: u64,
}
