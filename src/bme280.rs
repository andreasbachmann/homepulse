use bme280_rs::{AsyncBme280, Configuration, Sample};
use embassy_nrf::peripherals::{P1_10, P1_11, SERIAL20};
use embassy_nrf::twim::{self, Twim};
use embassy_nrf::{Peri, bind_interrupts, peripherals};
use embassy_time::Delay;
use static_cell::ConstStaticCell;

bind_interrupts!(struct Irqs {
    SERIAL20 => twim::InterruptHandler<peripherals::SERIAL20>;
});

pub struct Bme280<'d> {
    sensor: AsyncBme280<Twim<'d>, Delay>,
}
impl<'d> Bme280<'d> {
    pub async fn new(
        serial: Peri<'d, SERIAL20>,
        sda: Peri<'d, P1_10>,
        scl: Peri<'d, P1_11>,
    ) -> Result<Self, twim::Error> {
        let mut config = twim::Config::default();
        config.sda_pullup = true;
        config.scl_pullup = true;
        static RAM_BUFFER: ConstStaticCell<[u8; 16]> = ConstStaticCell::new([0; 16]);
        let twi = Twim::new(serial, Irqs, sda, scl, config, RAM_BUFFER.take());
        let mut sensor = AsyncBme280::new(twi, embassy_time::Delay);
        sensor.init().await?;
        sensor
            .set_sampling_configuration(Configuration::default())
            .await?;
        Ok(Self { sensor })
    }
    pub async fn read(&mut self) -> Result<Sample, twim::Error> {
        self.sensor.read_sample().await
    }
}
