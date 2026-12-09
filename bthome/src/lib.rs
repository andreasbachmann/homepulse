#![cfg_attr(not(test), no_std)]

pub const BTHOME_SERVICE_UUID: u16 = 0xFCD2;
pub const MAX_ENCODED_LEN: usize = 18;

const BTHOME_V2_HEADER: u8 = 0x40;
const PACKET_ID: u8 = 0x00;
const TEMPERATURE_ID: u8 = 0x02;
const HUMIDITY_ID: u8 = 0x03;
const PRESSURE_ID: u8 = 0x04;
const VOLTAGE_ID: u8 = 0x0C;

#[derive(Debug, PartialEq, Eq)]
pub enum ReadingError {
    TemperatureOutOfRange(i16),
    HumidityOutOfRange(u16),
    PressureOutOfRange(u32),
    BatteryOutOfRange(u16),
}

impl core::fmt::Display for ReadingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TemperatureOutOfRange(val) => {
                write!(f, "temperature out of range: {val} cC")
            }
            Self::HumidityOutOfRange(val) => {
                write!(f, "humidity out of range: {val} c%")
            }
            Self::PressureOutOfRange(val) => {
                write!(f, "pressure out of range: {val} Pa")
            }
            Self::BatteryOutOfRange(val) => {
                write!(f, "battery voltage out of range: {val} mV")
            }
        }
    }
}

impl core::error::Error for ReadingError {}

#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    InvalidLength,
    InvalidHeader(u8),
    InvalidReading(ReadingError),
    UnexpectedObjectId(u8),
    DuplicateObjectId(u8),
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidLength => write!(f, "invalid BTHome payload length"),
            Self::InvalidHeader(header) => write!(f, "invalid BTHome header: 0x{header:02X}"),
            Self::InvalidReading(error) => write!(f, "invalid sensor reading: {error}"),
            Self::UnexpectedObjectId(id) => write!(f, "unexpected BTHome object ID: 0x{id:02X}"),
            Self::DuplicateObjectId(id) => write!(f, "duplicate BTHome object ID: 0x{id:02X}"),
        }
    }
}

impl core::error::Error for DecodeError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::InvalidReading(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SensorReading {
    packet_id: Option<u8>,
    temperature_centicelsius: Option<i16>,
    humidity_centipercent: Option<u16>,
    pressure_pascal: Option<u32>,
    battery_millivolt: Option<u16>,
}

impl SensorReading {
    pub const fn new() -> Self {
        Self {
            packet_id: None,
            temperature_centicelsius: None,
            humidity_centipercent: None,
            pressure_pascal: None,
            battery_millivolt: None,
        }
    }

    pub const fn with_packet_id(mut self, packet_id: u8) -> Self {
        self.packet_id = Some(packet_id);
        self
    }

    pub fn with_temperature_centicelsius(
        mut self,
        temperature_centicelsius: i16,
    ) -> Result<Self, ReadingError> {
        if !(-4500..=8500).contains(&temperature_centicelsius) {
            return Err(ReadingError::TemperatureOutOfRange(
                temperature_centicelsius,
            ));
        }
        self.temperature_centicelsius = Some(temperature_centicelsius);
        Ok(self)
    }

    pub fn with_humidity_centipercent(
        mut self,
        humidity_centipercent: u16,
    ) -> Result<Self, ReadingError> {
        if !(0..=10_000).contains(&humidity_centipercent) {
            return Err(ReadingError::HumidityOutOfRange(humidity_centipercent));
        }
        self.humidity_centipercent = Some(humidity_centipercent);
        Ok(self)
    }

    pub fn with_pressure_pascal(mut self, pressure_pascal: u32) -> Result<Self, ReadingError> {
        if !(80_000..=110_000).contains(&pressure_pascal) {
            return Err(ReadingError::PressureOutOfRange(pressure_pascal));
        }
        self.pressure_pascal = Some(pressure_pascal);
        Ok(self)
    }

    pub fn with_battery_millivolt(mut self, battery_millivolt: u16) -> Result<Self, ReadingError> {
        if !(1800..=4500).contains(&battery_millivolt) {
            return Err(ReadingError::BatteryOutOfRange(battery_millivolt));
        }
        self.battery_millivolt = Some(battery_millivolt);
        Ok(self)
    }

    pub const fn is_empty(&self) -> bool {
        self.packet_id.is_none()
            && self.temperature_centicelsius.is_none()
            && self.humidity_centipercent.is_none()
            && self.pressure_pascal.is_none()
            && self.battery_millivolt.is_none()
    }

    pub const fn packet_id(&self) -> Option<u8> {
        self.packet_id
    }

    pub fn temperature_celsius(&self) -> Option<f32> {
        self.temperature_centicelsius.map(|v| v as f32 / 100.0)
    }

    pub fn humidity_percent(&self) -> Option<f32> {
        self.humidity_centipercent.map(|v| v as f32 / 100.0)
    }

    pub fn pressure_hectopascal(&self) -> Option<f32> {
        self.pressure_pascal.map(|v| v as f32 / 100.0)
    }

    pub fn battery_volt(&self) -> Option<f32> {
        self.battery_millivolt.map(|v| v as f32 / 1000.0)
    }

    pub fn encode_bthome_v2(&self) -> ([u8; MAX_ENCODED_LEN], usize) {
        let mut buf = [0u8; MAX_ENCODED_LEN];
        let uuid_bytes = BTHOME_SERVICE_UUID.to_le_bytes();
        buf[0] = uuid_bytes[0];
        buf[1] = uuid_bytes[1];
        buf[2] = BTHOME_V2_HEADER;
        let mut len = 3;

        if let Some(packet_id) = self.packet_id {
            buf[len] = PACKET_ID;
            buf[len + 1] = packet_id;
            len += 2;
        }
        if let Some(temp) = self.temperature_centicelsius {
            let bytes = temp.to_le_bytes();
            buf[len] = TEMPERATURE_ID;
            buf[len + 1] = bytes[0];
            buf[len + 2] = bytes[1];
            len += 3;
        }
        if let Some(humidity) = self.humidity_centipercent {
            let bytes = humidity.to_le_bytes();
            buf[len] = HUMIDITY_ID;
            buf[len + 1] = bytes[0];
            buf[len + 2] = bytes[1];
            len += 3;
        }
        if let Some(pressure) = self.pressure_pascal {
            let bytes = pressure.to_le_bytes();
            buf[len] = PRESSURE_ID;
            buf[len + 1] = bytes[0];
            buf[len + 2] = bytes[1];
            buf[len + 3] = bytes[2];
            len += 4;
        }
        if let Some(voltage) = self.battery_millivolt {
            let bytes = voltage.to_le_bytes();
            buf[len] = VOLTAGE_ID;
            buf[len + 1] = bytes[0];
            buf[len + 2] = bytes[1];
            len += 3;
        }

        (buf, len)
    }

    pub fn decode_bthome_v2(payload: &[u8]) -> Result<SensorReading, DecodeError> {
        let Some((&header, mut rest)) = payload.split_first() else {
            return Err(DecodeError::InvalidLength);
        };
        if header != BTHOME_V2_HEADER {
            return Err(DecodeError::InvalidHeader(header));
        }

        let mut reading = SensorReading::new();
        while let Some((&object_id, after_id)) = rest.split_first() {
            match object_id {
                PACKET_ID => {
                    if reading.packet_id.is_some() {
                        return Err(DecodeError::DuplicateObjectId(object_id));
                    }
                    let Some((&val, next)) = after_id.split_first() else {
                        return Err(DecodeError::InvalidLength);
                    };
                    reading = reading.with_packet_id(val);
                    rest = next;
                }
                TEMPERATURE_ID => {
                    if reading.temperature_centicelsius.is_some() {
                        return Err(DecodeError::DuplicateObjectId(object_id));
                    }
                    let Some((bytes, next)) = after_id.split_first_chunk::<2>() else {
                        return Err(DecodeError::InvalidLength);
                    };
                    let val = i16::from_le_bytes(*bytes);
                    reading = reading
                        .with_temperature_centicelsius(val)
                        .map_err(DecodeError::InvalidReading)?;
                    rest = next;
                }
                HUMIDITY_ID => {
                    if reading.humidity_centipercent.is_some() {
                        return Err(DecodeError::DuplicateObjectId(object_id));
                    }
                    let Some((bytes, next)) = after_id.split_first_chunk::<2>() else {
                        return Err(DecodeError::InvalidLength);
                    };
                    let val = u16::from_le_bytes(*bytes);
                    reading = reading
                        .with_humidity_centipercent(val)
                        .map_err(DecodeError::InvalidReading)?;
                    rest = next;
                }
                PRESSURE_ID => {
                    if reading.pressure_pascal.is_some() {
                        return Err(DecodeError::DuplicateObjectId(object_id));
                    }
                    let Some((bytes, next)) = after_id.split_first_chunk::<3>() else {
                        return Err(DecodeError::InvalidLength);
                    };
                    let val = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]);
                    reading = reading
                        .with_pressure_pascal(val)
                        .map_err(DecodeError::InvalidReading)?;
                    rest = next;
                }
                VOLTAGE_ID => {
                    if reading.battery_millivolt.is_some() {
                        return Err(DecodeError::DuplicateObjectId(object_id));
                    }
                    let Some((bytes, next)) = after_id.split_first_chunk::<2>() else {
                        return Err(DecodeError::InvalidLength);
                    };
                    let val = u16::from_le_bytes(*bytes);
                    reading = reading
                        .with_battery_millivolt(val)
                        .map_err(DecodeError::InvalidReading)?;
                    rest = next;
                }
                other => return Err(DecodeError::UnexpectedObjectId(other)),
            }
        }

        if reading.is_empty() {
            return Err(DecodeError::InvalidLength);
        }

        Ok(reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_reading() -> SensorReading {
        SensorReading::new()
            .with_packet_id(1)
            .with_temperature_centicelsius(2350)
            .unwrap()
            .with_humidity_centipercent(4850)
            .unwrap()
            .with_pressure_pascal(101_350)
            .unwrap()
            .with_battery_millivolt(2850)
            .unwrap()
    }

    #[test]
    fn encodes_and_decodes_full_payload_wire_compatibly() {
        let reading = full_reading();
        let (packet, len) = reading.encode_bthome_v2();
        assert_eq!(len, 18);
        assert_eq!(
            &packet[..len],
            &[
                0xD2, 0xFC, 0x40, 0x00, 0x01, 0x02, 0x2E, 0x09, 0x03, 0xF2, 0x12, 0x04, 0xE6, 0x8B,
                0x01, 0x0C, 0x22, 0x0B
            ]
        );
        assert_eq!(
            SensorReading::decode_bthome_v2(&packet[2..len]),
            Ok(reading)
        );
    }

    #[test]
    fn encodes_and_decodes_partial_subset_of_fields() {
        let reading = SensorReading::new()
            .with_temperature_centicelsius(-525)
            .unwrap()
            .with_battery_millivolt(3100)
            .unwrap();
        let (packet, len) = reading.encode_bthome_v2();
        assert_eq!(len, 9);
        assert_eq!(
            SensorReading::decode_bthome_v2(&packet[2..len]),
            Ok(reading)
        );
        assert_eq!(reading.packet_id(), None);
        assert_eq!(reading.temperature_celsius(), Some(-5.25));
        assert_eq!(reading.humidity_percent(), None);
        assert_eq!(reading.pressure_hectopascal(), None);
        assert_eq!(reading.battery_volt(), Some(3.1));
    }

    #[test]
    fn rejects_unexpected_object_ids() {
        let (mut packet, len) = full_reading().encode_bthome_v2();
        for index in [3, 5, 8, 11, 15] {
            let original = packet[index];
            packet[index] = 0xCA;
            assert_eq!(
                SensorReading::decode_bthome_v2(&packet[2..len]),
                Err(DecodeError::UnexpectedObjectId(0xCA))
            );
            packet[index] = original;
        }
    }

    #[test]
    fn rejects_duplicate_object_ids() {
        let payload = [BTHOME_V2_HEADER, PACKET_ID, 1, PACKET_ID, 2];
        assert_eq!(
            SensorReading::decode_bthome_v2(&payload),
            Err(DecodeError::DuplicateObjectId(PACKET_ID))
        );
    }

    #[test]
    fn rejects_empty_or_truncated_payload() {
        assert_eq!(
            SensorReading::decode_bthome_v2(&[]),
            Err(DecodeError::InvalidLength)
        );
        assert_eq!(
            SensorReading::decode_bthome_v2(&[BTHOME_V2_HEADER]),
            Err(DecodeError::InvalidLength)
        );
        assert_eq!(
            SensorReading::decode_bthome_v2(&[BTHOME_V2_HEADER, TEMPERATURE_ID, 0x2E]),
            Err(DecodeError::InvalidLength)
        );
    }

    #[test]
    fn rejects_invalid_header() {
        let (mut packet, len) = full_reading().encode_bthome_v2();
        packet[2] = 0x41;
        assert_eq!(
            SensorReading::decode_bthome_v2(&packet[2..len]),
            Err(DecodeError::InvalidHeader(0x41))
        );
    }

    #[test]
    fn rejects_bad_temperature_values() {
        for val in [-4501_i16, 8501] {
            assert_eq!(
                SensorReading::new().with_temperature_centicelsius(val),
                Err(ReadingError::TemperatureOutOfRange(val))
            );
        }
    }

    #[test]
    fn rejects_bad_humidity_values() {
        assert_eq!(
            SensorReading::new().with_humidity_centipercent(10_001),
            Err(ReadingError::HumidityOutOfRange(10_001))
        );
    }

    #[test]
    fn rejects_bad_pressure_values() {
        for val in [79_999_u32, 110_001] {
            assert_eq!(
                SensorReading::new().with_pressure_pascal(val),
                Err(ReadingError::PressureOutOfRange(val))
            );
        }
    }

    #[test]
    fn rejects_bad_battery_values() {
        for val in [0_u16, 1799, 4501] {
            assert_eq!(
                SensorReading::new().with_battery_millivolt(val),
                Err(ReadingError::BatteryOutOfRange(val))
            );
        }
    }
}
