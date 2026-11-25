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
pub struct SensorReading {
    temperature_cc: i16,
    battery_mv: u16,
}
impl SensorReading {
    pub fn validate(&self) -> Result<(), ReadingError> {
        if !(-4500..=8500).contains(&self.temperature_cc) {
            Err(ReadingError::TemperatureOutOfRange(self.temperature_cc))
        } else if !(2600..=3650).contains(&self.battery_mv) {
            Err(ReadingError::BatteryOutOfRange(self.battery_mv))
        } else {
            Ok(())
        }
    }

    pub fn encode_bthome_v2(&self) -> Result<[u8; 9], ReadingError> {
        self.validate()?;
        let temperature_bytes: [u8; 2] = self.temperature_cc.to_le_bytes();
        let voltage_bytes: [u8; 2] = self.battery_mv.to_le_bytes();

        Ok([
            BTHOME_SERVICE_UUID[0],
            BTHOME_SERVICE_UUID[1],
            BTHOME_V2_HEADER,
            BTHOME_TEMP_ID,
            temperature_bytes[0],
            temperature_bytes[1],
            BTHOME_VOLT_ID,
            voltage_bytes[0],
            voltage_bytes[1],
        ])
    }
}


#[cfg(test)]
mod tests{
    use super::*;

    fn valid_sensor_data() -> SensorReading {
        SensorReading { temperature_cc: 2350, battery_mv: 2850 }
    }

    #[test]
    fn accepts_valid_values() {
        let reading = valid_sensor_data();
        assert_eq!(reading.encode_bthome_v2(), Ok([0xD2, 0xFC, 0x40, 0x02, 0x2E, 0x09, 0x0C, 0x22, 0x0B]));
    }

    #[test]
    fn rejects_bad_temperature_values() {
        let mut reading = valid_sensor_data();
        let bad: [i16; 2] = [-4501, 8501];
        for val in bad {
            reading.temperature_cc = val;
            assert_eq!(reading.encode_bthome_v2(), Err(ReadingError::TemperatureOutOfRange(val)));
        }     
    }
    #[test]
    fn rejects_bad_battery_values() {
        let mut reading = valid_sensor_data();
        let bad: [u16; 3] = [0, 2599, 3651];
        for val in bad {
            reading.battery_mv = val;
            assert_eq!(reading.encode_bthome_v2(), Err(ReadingError::BatteryOutOfRange(val)));
        }   
    }
}