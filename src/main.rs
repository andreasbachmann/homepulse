#![no_std]
#![no_main]

use defmt::info;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_nrf::gpio::{Level, Output, OutputDrive};
use embassy_time::Timer;
use panic_probe as _;

use bthome::SensorReading;

struct StatusLed<'d> {
    pin: Output<'d>,
}

impl<'d> StatusLed<'d> {
    fn new(pin: Output<'d>) -> Self {        
        Self { pin }
    }

    fn on(&mut self) {
        self.pin.set_low();
        info!("Led ON");
    }

    fn off(&mut self) {
        self.pin.set_high();
        info!("Led OFF");
    }
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let peripherals = embassy_nrf::init(Default::default());
    info!("nRF54L15 online!");
    let mut led = StatusLed::new(Output::new(
        peripherals.P2_00,
        Level::High,
        OutputDrive::Standard)
    );

    loop {
        led.on();
        Timer::after_millis(100).await;

        led.off();
        Timer::after_millis(500).await;
    }
}
