#![no_std]
#![no_main]

mod battery;
mod ble;
mod bme280;
mod board;
mod wdt;

use defmt::info;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use panic_probe as _;

use crate::battery::BatteryMonitor;
use crate::ble::{Antenna, BleBroadcaster};
use crate::bme280::Bme280;
use crate::board::Board;
use crate::wdt::WatchdogTimer;
use bthome::SensorReading;

const NODE_SLEEP_INTERVAL: Duration = Duration::from_secs(90);
const WDT_TIMEOUT_SECS: u32 = 120;
const MAX_CONSECUTIVE_FAILURES: u8 = 3;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let board = Board::init();
    let mut wdt = WatchdogTimer::start(board.wdt, WDT_TIMEOUT_SECS);
    let mut battery =
        BatteryMonitor::new(board.saadc, board.battery_voltage, board.battery_switch).await;
    let mut bme280 = Bme280::new(board.i2c, board.i2c_sda, board.i2c_scl);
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
    let mut consecutive_failures: u8 = 0;
    loop {
        let battery_mv = battery.read_mv().await;
        let cycle_ok = match build_bthome_packet(packet_id, &mut bme280, battery_mv).await {
            Some((packet, len)) => match ble.broadcast(&packet[..len]).await {
                Ok(()) => {
                    defmt::debug!("packet {} sent: {:02X}", packet_id, &packet[..len]);
                    packet_id = packet_id.wrapping_add(1);
                    true
                }
                Err(e) => {
                    defmt::error!("BLE broadcast failed: {:?}", e);
                    false
                }
            },
            None => false,
        };

        if cycle_ok {
            consecutive_failures = 0;
            wdt.pet();
        } else {
            consecutive_failures = consecutive_failures.saturating_add(1);
            if consecutive_failures < MAX_CONSECUTIVE_FAILURES {
                wdt.pet();
            } else {
                defmt::error!(
                    "Reached {} consecutive failures; withholding WDT pet for reset",
                    consecutive_failures
                );
            }
        }

        Board::prepare_for_sleep();
        Timer::after(NODE_SLEEP_INTERVAL).await;
    }
}

async fn build_bthome_packet(
    packet_id: u8,
    sensor: &mut Bme280<'_>,
    battery_mv: u16,
) -> Option<([u8; bthome::MAX_ENCODED_LEN], usize)> {
    let sample = match sensor.read().await {
        Ok(s) => s,
        Err(e) => {
            defmt::error!("BME280 read failed: {:?}", e);
            return None;
        }
    };
    let (Some(t), Some(h), Some(p)) = (sample.temperature, sample.humidity, sample.pressure) else {
        defmt::warn!("BME280 returned incomplete sample");
        return None;
    };

    let reading = SensorReading::new()
        .with_packet_id(packet_id)
        .with_temperature_centicelsius((t * 100.0) as i16)
        .and_then(|r| r.with_humidity_centipercent((h * 100.0) as u16))
        .and_then(|r| r.with_pressure_pascal(p as u32))
        .and_then(|r| r.with_battery_millivolt(battery_mv));

    let Ok(reading) = reading else {
        defmt::warn!(
            "Sensor reading out of range: t={}, h={}, p={}, mv={}",
            t,
            h,
            p,
            battery_mv
        );
        return None;
    };

    Some(reading.encode_bthome_v2())
}
