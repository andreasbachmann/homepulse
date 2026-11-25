#![no_std]
#![no_main]

use defmt::info;
use defmt_rtt as _;
use embassy_executor::Spawner;
use panic_probe as _;

use bthome::SensorReading;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let Ok(reading) = SensorReading::new(2350, 2850) else {
        info!("Invalid reading!");
        return;
    };
    info!("Reading: {}", reading.encode_bthome_v2())
}
