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
}
