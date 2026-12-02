#![no_std]
#![no_main]

mod battery;
mod ble;
mod bme280;
mod board;

use defmt::info;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_time::Timer;
use panic_probe as _;

use crate::battery::BatteryMonitor;
use crate::ble::{Antenna, BleBroadcaster};
use crate::bme280::Bme280;
use crate::board::Board;
use bthome::SensorReading;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let board = Board::init();
    let mut battery =
        BatteryMonitor::new(board.saadc, board.battery_voltage, board.battery_switch).await;
    let mut bme280 = match Bme280::new(board.i2c, board.i2c_sda, board.i2c_scl).await {
        Ok(sensor) => {
            info!("BME280 init succesful");
            Some(sensor)
        }
        Err(e) => {
            defmt::error!("BME280 init failed: {:?}", e);
            None
        }
    };
    let mut ble = match BleBroadcaster::new(
        spawner,
        Antenna::Onboard,
        board.antenna_power,
        board.antenna_select,
        board.mpsl,
        board.sdc,
        board.cracen,
    ) {
        Ok(ble) => {
            info!("BLE init successful");
            ble
        }
        Err(e) => {
            defmt::error!("BLE init failed: {:?}", e);
            return;
        }
    };
    let mut packet_id: u8 = 0;
    loop {
        let battery_mv = battery.read_mv().await;
        info!("Battery in mV: {}", battery_mv);
        if let Some(sensor) = &mut bme280
            && let Some(packet) = build_bthome_packet(packet_id, sensor, battery_mv).await
        {
            info!("{:02X}", packet);
            if let Err(e) = ble.broadcast(&packet).await {
                defmt::error!("BLE broadcast failed: {:?}", e);
            }
        }
        packet_id = packet_id.wrapping_add(1);
        Board::prepare_for_sleep();
        Timer::after_secs(10).await;
    }
}

async fn build_bthome_packet(
    packet_id: u8,
    sensor: &mut Bme280<'_>,
    battery_mv: u16,
) -> Option<[u8; 18]> {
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

    let Ok(reading) = SensorReading::new(
        packet_id,
        (t * 100.0) as i16,
        (h * 100.0) as u16,
        p as u32,
        battery_mv,
    ) else {
        defmt::warn!("Sensor reading out of range");
        return None;
    };

    Some(reading.encode_bthome_v2())
}
