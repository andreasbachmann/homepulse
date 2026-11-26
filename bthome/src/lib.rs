#![cfg_attr(not(test), no_std)]

const BTHOME_SERVICE_UUID: [u8; 2] = 0xFCD2_u16.to_le_bytes();
const BTHOME_V2_HEADER: u8 = 0x40;
const BTHOME_TEMP_ID: u8 = 0x02;
const BTHOME_HUM_ID: u8 = 0x03;
const BTHOME_PRESS_ID: u8 = 0x04;
const BTHOME_VOLT_ID: u8 = 0x0C;

#[derive(Debug, PartialEq, Eq)]
pub enum ReadingError {
    TemperatureOutOfRange(i16),
    HumidityOutOfRange(u16),
    PressureOutOfRange(u32),
    BatteryOutOfRange(u16),
}
#[derive(Debug, PartialEq)]
pub struct SensorReading {
    temperature_cc: i16,
    humidity_pct: u16,
    pressure_pa: u32,
    battery_mv: u16,
}
impl SensorReading {
    pub fn new(
        temperature_cc: i16,
        humidity_pct: u16,
        pressure_pa: u32,
        battery_mv: u16,
    ) -> Result<Self, ReadingError> {
        let reading = Self {
            temperature_cc,
            humidity_pct,
            pressure_pa,
            battery_mv,
        };
        reading.validate()?;
        Ok(reading)
    }

    fn validate(&self) -> Result<(), ReadingError> {
        if !(-4500..=8500).contains(&self.temperature_cc) {
            Err(ReadingError::TemperatureOutOfRange(self.temperature_cc))
        } else if !(2600..=4200).contains(&self.battery_mv) {
            Err(ReadingError::BatteryOutOfRange(self.battery_mv))
        } else if !(0..=10_000).contains(&self.humidity_pct) {
            Err(ReadingError::HumidityOutOfRange(self.humidity_pct))
        } else if !(80_000..=110_000).contains(&self.pressure_pa) {
            Err(ReadingError::PressureOutOfRange(self.pressure_pa))
        } else {
            Ok(())
        }
    }

    pub fn encode_bthome_v2(&self) -> [u8; 16] {
        let temperature_bytes: [u8; 2] = self.temperature_cc.to_le_bytes();
        let humidity_bytes: [u8; 2] = self.humidity_pct.to_le_bytes();
        let pressure_bytes: [u8; 4] = self.pressure_pa.to_le_bytes();
        let voltage_bytes: [u8; 2] = self.battery_mv.to_le_bytes();
        [
            BTHOME_SERVICE_UUID[0],
            BTHOME_SERVICE_UUID[1],
            BTHOME_V2_HEADER,
            BTHOME_TEMP_ID,
            temperature_bytes[0],
            temperature_bytes[1],
            BTHOME_HUM_ID,
            humidity_bytes[0],
            humidity_bytes[1],
            BTHOME_PRESS_ID,
            pressure_bytes[0],
            pressure_bytes[1],
            pressure_bytes[2],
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
        let reading = SensorReading::new(2350, 4850, 101_350, 2850).unwrap();
        assert_eq!(
            reading.encode_bthome_v2(),
            [
                0xD2, 0xFC, 0x40, 0x02, 0x2E, 0x09, 0x03, 0xF2, 0x12, 0x04, 0xE6, 0x8B, 0x01, 0x0C,
                0x22, 0x0B
            ]
        );
    }

    #[test]
    fn rejects_bad_temperature_values() {
        let bad: [i16; 2] = [-4501, 8501];
        for val in bad {
            assert_eq!(
                SensorReading::new(val, 4850, 101_350, 2850),
                Err(ReadingError::TemperatureOutOfRange(val))
            );
        }
    }
    #[test]
    fn rejects_bad_battery_values() {
        let bad: [u16; 3] = [0, 2599, 3651];
        for val in bad {
            assert_eq!(
                SensorReading::new(2350, 4850, 101_350, val),
                Err(ReadingError::BatteryOutOfRange(val))
            );
        }
    }
}
