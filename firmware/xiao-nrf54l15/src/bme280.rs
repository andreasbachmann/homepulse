use bme280_rs::{AsyncBme280, Configuration, Oversampling, Sample, SensorMode};
use embassy_nrf::peripherals::{P1_10, P1_11, SERIAL20};
use embassy_nrf::twim::{self, Twim};
use embassy_nrf::{Peri, bind_interrupts, peripherals};
use embassy_time::{Delay, Timer};
use static_cell::ConstStaticCell;

bind_interrupts!(struct Irqs {
    SERIAL20 => twim::InterruptHandler<peripherals::SERIAL20>;
});

pub struct Bme280<'d> {
    sensor: AsyncBme280<Twim<'d>, Delay>,
    initialized: bool,
}
impl<'d> Bme280<'d> {
    pub fn new(serial: Peri<'d, SERIAL20>, sda: Peri<'d, P1_10>, scl: Peri<'d, P1_11>) -> Self {
        let mut config = twim::Config::default();
        config.sda_pullup = true;
        config.scl_pullup = true;
        static RAM_BUFFER: ConstStaticCell<[u8; 16]> = ConstStaticCell::new([0; 16]);
        let twi = Twim::new(serial, Irqs, sda, scl, config, RAM_BUFFER.take());
        let sensor = AsyncBme280::new(twi, embassy_time::Delay);
        Self {
            sensor,
            initialized: false,
        }
    }

    pub async fn read(&mut self) -> Result<Sample, twim::Error> {
        if !self.initialized {
            self.sensor.init().await?;
            self.initialized = true;
        }
        let bme_config = Configuration::default()
            .with_temperature_oversampling(Oversampling::Oversample1)
            .with_humidity_oversampling(Oversampling::Oversample1)
            .with_pressure_oversampling(Oversampling::Oversample1)
            .with_sensor_mode(SensorMode::Forced);
        if let Err(error) = self.sensor.set_sampling_configuration(bme_config).await {
            self.initialized = false;
            return Err(error);
        }
        Timer::after_millis(15).await;
        match self.sensor.read_sample().await {
            Ok(sample) => Ok(sample),
            Err(error) => {
                self.initialized = false;
                Err(error)
            }
        }
    }
}
