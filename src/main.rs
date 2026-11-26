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

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_nrf::init(Default::default());
    let mut battery =
        BatteryMonitor::new(p.SAADC, p.P1_14, p.P1_15).await;
    let mut bme280 = match Bme280::new(p.SERIAL20, p.P1_10, p.P1_11).await {
        Ok(sensor) => {
            info!("BME280 initialized succesfully");
            Some(sensor)
        },
        Err(e) => {
            defmt::error!("BME280 init failed: {:?}", e);
            None
        }
    };
    
    loop {
        let battery_mv = battery.read_mv().await;
        if  let Some(sensor) = &mut bme280 {
            match sensor.read().await {
                Ok(sample) => {
                    info!(
                        "Temp: {:?} C, Hum: {:?} %, Press: {:?} Pa",
                        sample.temperature, sample.humidity, sample.pressure
                    );
                }
                Err(e) => defmt::error!("BME280 read failed: {:?}", e),
            }
        }
        info!("Battery in mV: {}", battery_mv);
        Timer::after_secs(1).await;
    }
}
