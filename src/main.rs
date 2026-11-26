#![no_std]
#![no_main]

mod battery;
mod bme280;

use defmt::info;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_time::Timer;
use panic_probe as _;

use crate::battery::BatteryMonitor;
use crate::bme280::Bme280;
use bthome::SensorReading;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_nrf::init(Default::default());
    let mut battery = BatteryMonitor::new(p.SAADC, p.P1_14, p.P1_15).await;
    let mut bme280 = match Bme280::new(p.SERIAL20, p.P1_10, p.P1_11).await {
        Ok(sensor) => {
            info!("BME280 initialized succesfully");
            Some(sensor)
        }
        Err(e) => {
            defmt::error!("BME280 init failed: {:?}", e);
            None
        }
    };

    loop {
        let battery_mv = battery.read_mv().await;
        info!("Battery in mV: {}", battery_mv);
        if let Some(sensor) = &mut bme280 {
            if let Some(packet) = build_bthome_packet(sensor, battery_mv).await {
                info!("{:02X}", packet);
            }
        }
        Timer::after_secs(1).await;
    }
}

async fn build_bthome_packet(sensor: &mut Bme280<'_>, battery_mv: u16) -> Option<[u8; 16]> {
    let sample = match sensor.read().await {
        Ok(s) => s,
        Err(e) => {
            defmt::error!("BME280 read failed: {:?}", e);
            return None;
        }
    };
    let (Some(t), Some(h), Some(p)) = (sample.temperature, sample.humidity, sample.pressure) else {
        return None;
    };

    let Ok(reading) =
        SensorReading::new((t * 100.0) as i16, (h * 100.0) as u16, p as u32, battery_mv)
    else {
        defmt::warn!("Sensor reading out of range");
        return None;
    };

    Some(reading.encode_bthome_v2())
}
