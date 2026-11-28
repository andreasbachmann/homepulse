use embassy_nrf::Peri;
use embassy_nrf::bind_interrupts;
use embassy_nrf::gpio::{Level, Output, OutputDrive};
use embassy_nrf::peripherals::{P1_14, P1_15, SAADC};
use embassy_nrf::saadc::{self, ChannelConfig, Config, Saadc};
use embassy_time::Timer;

const SETTLING_TIME_MS: u64 = 5;

bind_interrupts!(struct Irqs {
    SAADC => saadc::InterruptHandler;
});

pub struct BatteryMonitor<'d> {
    adc: Saadc<'d, 1>,
    switch: Output<'d>,
}
impl<'d> BatteryMonitor<'d> {
    pub async fn new(
        saadc: Peri<'d, SAADC>,
        adc_pin: Peri<'d, P1_14>,
        switch_pin: Peri<'d, P1_15>,
    ) -> Self {
        let switch = Output::new(switch_pin, Level::Low, OutputDrive::Standard);
        let channel_config = ChannelConfig::single_ended(adc_pin);
        let adc = Saadc::new(saadc, Irqs, Config::default(), [channel_config]);
        adc.calibrate().await;
        Self { adc, switch }
    }

    pub async fn read_mv(&mut self) -> u16 {
        let mut raw = [0i16; 1];
        self.switch.set_high();
        Timer::after_millis(SETTLING_TIME_MS).await;
        self.adc.sample(&mut raw).await;
        self.switch.set_low();
        raw_to_battery_mv(raw[0])
    }
}

fn raw_to_battery_mv(raw: i16) -> u16 {
    ((raw.max(0) as u32 * 7200) / 4096) as u16
}
