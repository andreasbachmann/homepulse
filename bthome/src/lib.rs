#![cfg_attr(not(test), no_std)]

pub const BTHOME_SERVICE_UUID: u16 = 0xFCD2;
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
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidLength => write!(f, "invalid BTHome payload length"),
            Self::InvalidHeader(header) => write!(f, "invalid BTHome header: 0x{header:02X}"),
            Self::InvalidReading(error) => write!(f, "invalid sensor reading: {error}"),
            Self::UnexpectedObjectId(id) => write!(f, "unexpected BTHome object ID: 0x{id:02X}"),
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

#[derive(Debug, PartialEq)]
pub struct SensorReading {
    packet_id: u8,
    temperature_centicelsius: i16,
    humidity_centipercent: u16,
    pressure_pascal: u32,
    battery_millivolt: u16,
}
impl SensorReading {
    pub fn new(
        packet_id: u8,
        temperature_centicelsius: i16,
        humidity_centipercent: u16,
        pressure_pascal: u32,
        battery_millivolt: u16,
    ) -> Result<Self, ReadingError> {
        let reading = Self {
            packet_id,
            temperature_centicelsius,
            humidity_centipercent,
            pressure_pascal,
            battery_millivolt,
        };
        reading.validate()?;
        Ok(reading)
    }

    fn validate(&self) -> Result<(), ReadingError> {
        if !(-4500..=8500).contains(&self.temperature_centicelsius) {
            Err(ReadingError::TemperatureOutOfRange(
                self.temperature_centicelsius,
            ))
        } else if !(1800..=4500).contains(&self.battery_millivolt) {
            Err(ReadingError::BatteryOutOfRange(self.battery_millivolt))
        } else if !(0..=10_000).contains(&self.humidity_centipercent) {
            Err(ReadingError::HumidityOutOfRange(self.humidity_centipercent))
        } else if !(80_000..=110_000).contains(&self.pressure_pascal) {
            Err(ReadingError::PressureOutOfRange(self.pressure_pascal))
        } else {
            Ok(())
        }
    }

    pub fn packet_id(&self) -> u8 {
        self.packet_id
    }
    pub fn temperature_celsius(&self) -> f32 {
        self.temperature_centicelsius as f32 / 100.0
    }

    pub fn humidity_percent(&self) -> f32 {
        self.humidity_centipercent as f32 / 100.0
    }

    pub fn pressure_hectopascal(&self) -> f32 {
        self.pressure_pascal as f32 / 100.0
    }

    pub fn battery_volt(&self) -> f32 {
        self.battery_millivolt as f32 / 1000.0
    }

    pub fn encode_bthome_v2(&self) -> [u8; 18] {
        let uuid_bytes: [u8; 2] = BTHOME_SERVICE_UUID.to_le_bytes();
        let temperature_bytes: [u8; 2] = self.temperature_centicelsius.to_le_bytes();
        let humidity_bytes: [u8; 2] = self.humidity_centipercent.to_le_bytes();
        let pressure_bytes: [u8; 4] = self.pressure_pascal.to_le_bytes();
        let voltage_bytes: [u8; 2] = self.battery_millivolt.to_le_bytes();
        [
            uuid_bytes[0],
            uuid_bytes[1],
            BTHOME_V2_HEADER,
            PACKET_ID,
            self.packet_id,
            TEMPERATURE_ID,
            temperature_bytes[0],
            temperature_bytes[1],
            HUMIDITY_ID,
            humidity_bytes[0],
            humidity_bytes[1],
            PRESSURE_ID,
            pressure_bytes[0],
            pressure_bytes[1],
            pressure_bytes[2],
            VOLTAGE_ID,
            voltage_bytes[0],
            voltage_bytes[1],
        ]
    }

    pub fn decode_bthome_v2(payload: &[u8]) -> Result<SensorReading, DecodeError> {
        if payload.len() != 16 {
            return Err(DecodeError::InvalidLength);
        }
        if payload[0] != BTHOME_V2_HEADER {
            return Err(DecodeError::InvalidHeader(payload[0]));
        }
        if payload[1] != PACKET_ID {
            return Err(DecodeError::UnexpectedObjectId(payload[1]));
        }
        if payload[3] != TEMPERATURE_ID {
            return Err(DecodeError::UnexpectedObjectId(payload[3]));
        }
        if payload[6] != HUMIDITY_ID {
            return Err(DecodeError::UnexpectedObjectId(payload[6]));
        }
        if payload[9] != PRESSURE_ID {
            return Err(DecodeError::UnexpectedObjectId(payload[9]));
        }
        if payload[13] != VOLTAGE_ID {
            return Err(DecodeError::UnexpectedObjectId(payload[13]));
        }

        let packet_id = payload[2];
        let temperature_centicelsius = i16::from_le_bytes([payload[4], payload[5]]);
        let humidity_centipercent = u16::from_le_bytes([payload[7], payload[8]]);
        let pressure_pascal = u32::from_le_bytes([payload[10], payload[11], payload[12], 0]);
        let battery_millivolt = u16::from_le_bytes([payload[14], payload[15]]);

        SensorReading::new(
            packet_id,
            temperature_centicelsius,
            humidity_centipercent,
            pressure_pascal,
            battery_millivolt,
        )
        .map_err(DecodeError::InvalidReading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_valid_values() {
        let reading = SensorReading::new(1, 2350, 4850, 101_350, 2850).unwrap();
        let packet = reading.encode_bthome_v2();
        assert_eq!(
            packet,
            [
                0xD2, 0xFC, 0x40, 0x00, 0x01, 0x02, 0x2E, 0x09, 0x03, 0xF2, 0x12, 0x04, 0xE6, 0x8B,
                0x01, 0x0C, 0x22, 0x0B
            ]
        );
        assert_eq!(SensorReading::decode_bthome_v2(&packet[2..]), Ok(reading),);
    }

    #[test]
    fn rejects_unexpected_object_ids() {
        let reading = SensorReading::new(1, 2350, 4850, 101_350, 2850).unwrap();
        for index in [3, 5, 8, 11, 15] {
            let mut packet = reading.encode_bthome_v2();
            packet[index] = 0xCA;
            assert_eq!(
                SensorReading::decode_bthome_v2(&packet[2..]),
                Err(DecodeError::UnexpectedObjectId(0xCA))
            );
        }
    }

    #[test]
    fn rejects_packet_of_invalid_length() {
        let packet = SensorReading::new(1, 2350, 4850, 101_350, 2850)
            .unwrap()
            .encode_bthome_v2();
        assert_eq!(
            SensorReading::decode_bthome_v2(&packet[4..]),
            Err(DecodeError::InvalidLength)
        )
    }

    #[test]
    fn rejects_invalid_header() {
        let mut packet = SensorReading::new(1, 2350, 4850, 101_350, 2850)
            .unwrap()
            .encode_bthome_v2();
        packet[2] = 0x41;
        assert_eq!(
            SensorReading::decode_bthome_v2(&packet[2..]),
            Err(DecodeError::InvalidHeader(0x41))
        );
    }

    #[test]
    fn rejects_bad_temperature_values() {
        let bad: [i16; 2] = [-4501, 8501];
        for val in bad {
            assert_eq!(
                SensorReading::new(1, val, 4850, 101_350, 2850),
                Err(ReadingError::TemperatureOutOfRange(val))
            );
        }
    }

    #[test]
    fn rejects_bad_humidity_values() {
        assert_eq!(
            SensorReading::new(1, 2350, 10_001, 101_350, 2850),
            Err(ReadingError::HumidityOutOfRange(10_001))
        );
    }

    #[test]
    fn rejects_bad_pressure_values() {
        let bad: [u32; 2] = [79_999, 110_001];
        for val in bad {
            assert_eq!(
                SensorReading::new(1, 2350, 4850, val, 2850),
                Err(ReadingError::PressureOutOfRange(val))
            );
        }
    }

    #[test]
    fn rejects_bad_battery_values() {
        let bad: [u16; 3] = [0, 1799, 4501];
        for val in bad {
            assert_eq!(
                SensorReading::new(1, 2350, 4850, 101_350, val),
                Err(ReadingError::BatteryOutOfRange(val))
            );
        }
    }
}
