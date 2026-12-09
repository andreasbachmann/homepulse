use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct TelemetryReport {
    pub node_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packet_id: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature_celsius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub humidity_percent: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure_hectopascal: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_volt: Option<f32>,
    pub rssi_dbm: i16,
    pub received_packets: u64,
    pub dropped_packets: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleState {
    Started,
    Stopped,
    Crashed,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct HubLifecycleEvent {
    pub event: LifecycleState,
    pub reason: String,
    pub version: &'static str,
    pub occurrence: u8,
}

impl HubLifecycleEvent {
    pub fn new(event: LifecycleState, reason: impl Into<String>) -> Self {
        Self {
            event,
            reason: reason.into(),
            version: env!("CARGO_PKG_VERSION"),
            occurrence: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_lifecycle_event_for_telegraf() {
        let event = HubLifecycleEvent::new(LifecycleState::Stopped, "sigterm");
        let json = serde_json::to_value(&event).expect("lifecycle event should serialize");

        assert_eq!(json["event"], "stopped");
        assert_eq!(json["reason"], "sigterm");
        assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(json["occurrence"], 1);
    }

    #[test]
    fn omits_missing_optional_sensor_fields_in_json() {
        let report = TelemetryReport {
            node_id: String::from("balcony"),
            packet_id: None,
            temperature_celsius: Some(21.5),
            humidity_percent: None,
            pressure_hectopascal: None,
            battery_volt: Some(3.15),
            rssi_dbm: -64,
            received_packets: 1,
            dropped_packets: 0,
        };
        let json = serde_json::to_value(&report).expect("telemetry report should serialize");
        let object = json.as_object().expect("telemetry should be JSON object");

        assert_eq!(object["node_id"], "balcony");
        assert_eq!(object["temperature_celsius"], 21.5);
        assert!(object.contains_key("battery_volt"));
        assert!(!object.contains_key("packet_id"));
        assert!(!object.contains_key("humidity_percent"));
        assert!(!object.contains_key("pressure_hectopascal"));
    }
}
