use cortex_m::register::fpscr::{self, Fpscr};
use embassy_nrf::Peri;
use embassy_nrf::peripherals::{
    CRACEN, P1_10, P1_11, P1_14, P1_15, P2_03, P2_05, SAADC, SERIAL20, WDT0,
};

const FPU_EXCEPTION_MASK: u32 = 0x0000_009F;

pub struct Board {
    pub i2c: Peri<'static, SERIAL20>,
    pub i2c_sda: Peri<'static, P1_10>,
    pub i2c_scl: Peri<'static, P1_11>,
    pub saadc: Peri<'static, SAADC>,
    pub battery_voltage: Peri<'static, P1_14>,
    pub battery_switch: Peri<'static, P1_15>,
    pub antenna_power: Peri<'static, P2_03>,
    pub antenna_select: Peri<'static, P2_05>,
    pub mpsl: nrf_mpsl::Peripherals<'static>,
    pub sdc: nrf_sdc::Peripherals<'static>,
    pub cracen: Peri<'static, CRACEN>,
    pub wdt: Peri<'static, WDT0>,
}
impl Board {
    pub fn init() -> Self {
        let mut config = embassy_nrf::config::Config::default();
        config.clock_speed = embassy_nrf::config::ClockSpeed::CK128;
        let p = embassy_nrf::init(config);
        let mpsl = nrf_mpsl::Peripherals::new(
            p.GRTC_CH7,
            p.GRTC_CH8,
            p.GRTC_CH9,
            p.GRTC_CH10,
            p.GRTC_CH11,
            p.TIMER10,
            p.TIMER20,
            p.TEMP,
            p.PPI10_CH0,
            p.PPI20_CH1,
            p.PPIB11_CH0,
            p.PPIB21_CH0,
        );
        let sdc = nrf_sdc::Peripherals::new(
            p.PPI00_CH1,
            p.PPI00_CH3,
            p.PPI10_CH1,
            p.PPI10_CH2,
            p.PPI10_CH3,
            p.PPI10_CH4,
            p.PPI10_CH5,
            p.PPI10_CH6,
            p.PPI10_CH7,
            p.PPI10_CH8,
            p.PPI10_CH9,
            p.PPI10_CH10,
            p.PPI10_CH11,
            p.PPIB00_CH1,
            p.PPIB00_CH2,
            p.PPIB00_CH3,
            p.PPIB10_CH1,
            p.PPIB10_CH2,
            p.PPIB10_CH3,
        );
        Self {
            i2c: p.SERIAL20,
            i2c_sda: p.P1_10,
            i2c_scl: p.P1_11,
            saadc: p.SAADC,
            battery_voltage: p.P1_14,
            battery_switch: p.P1_15,
            antenna_power: p.P2_03,
            antenna_select: p.P2_05,
            mpsl,
            sdc,
            cracen: p.CRACEN,
            wdt: p.WDT0,
        }
    }
    pub fn prepare_for_sleep() {
        let cleaned = fpscr::read().bits() & !FPU_EXCEPTION_MASK;
        unsafe { fpscr::write(Fpscr::from_bits(cleaned)) };
        let _ = fpscr::read();
        cortex_m::asm::dsb();
    }
}
