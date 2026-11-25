#![cfg_attr(not(test), no_std)]

const BTHOME_SERVICE_UUID: [u8; 2] = 0xFCD2_u16.to_le_bytes();
const BTHOME_V2_HEADER: u8 = 0x40;
const BTHOME_TEMP_ID: u8 = 0x02;
const BTHOME_VOLT_ID: u8 = 0x0C;

#[derive(Debug, PartialEq, Eq)]
pub enum ReadingError {
    TemperatureOutOfRange(i16),
    BatteryOutOfRange(u16),
}
#[derive(Debug, PartialEq)]
pub struct SensorReading {
    temperature_cc: i16,
    battery_mv: u16,
}
impl SensorReading {
    pub fn new(temperature_cc: i16, battery_mv: u16) -> Result<Self, ReadingError> {
        let reading = Self {
            temperature_cc,
            battery_mv,
        };
        reading.validate()?;
        Ok(reading)
    }

    pub fn validate(&self) -> Result<(), ReadingError> {
        if !(-4500..=8500).contains(&self.temperature_cc) {
            Err(ReadingError::TemperatureOutOfRange(self.temperature_cc))
        } else if !(2600..=3650).contains(&self.battery_mv) {
            Err(ReadingError::BatteryOutOfRange(self.battery_mv))
        } else {
            Ok(())
        }
    }

    pub fn encode_bthome_v2(&self) -> [u8; 9] {
        let temperature_bytes: [u8; 2] = self.temperature_cc.to_le_bytes();
        let voltage_bytes: [u8; 2] = self.battery_mv.to_le_bytes();
        [
            BTHOME_SERVICE_UUID[0],
            BTHOME_SERVICE_UUID[1],
            BTHOME_V2_HEADER,
            BTHOME_TEMP_ID,
            temperature_bytes[0],
            temperature_bytes[1],
            BTHOME_VOLT_ID,
            voltage_bytes[0],
            voltage_bytes[1],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_values() {
        let reading = SensorReading::new(2350, 2850).unwrap();
        assert_eq!(
            reading.encode_bthome_v2(),
            [0xD2, 0xFC, 0x40, 0x02, 0x2E, 0x09, 0x0C, 0x22, 0x0B]
        );
    }

    #[test]
    fn rejects_bad_temperature_values() {
        let bad: [i16; 2] = [-4501, 8501];
        for val in bad {
            assert_eq!(
                SensorReading::new(val, 2850),
                Err(ReadingError::TemperatureOutOfRange(val))
            );
        }
    }
    #[test]
    fn rejects_bad_battery_values() {
        let bad: [u16; 3] = [0, 2599, 3651];
        for val in bad {
            assert_eq!(
                SensorReading::new(2350, val),
                Err(ReadingError::BatteryOutOfRange(val))
            );
        }
    }
}
