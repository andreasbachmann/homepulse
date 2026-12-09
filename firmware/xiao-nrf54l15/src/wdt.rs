use embassy_nrf::Peri;
use embassy_nrf::peripherals::WDT0;
use embassy_nrf::wdt::{Config, HaltConfig, SleepConfig, Watchdog, WatchdogHandle};

const LFCLK_HZ: u32 = 32_768;

pub struct WatchdogTimer {
    handle: Option<WatchdogHandle>,
}

impl WatchdogTimer {
    pub fn start(wdt: Peri<'static, WDT0>, timeout_secs: u32) -> Self {
        let mut config = Config::default();
        config.timeout_ticks = timeout_secs * LFCLK_HZ;
        config.action_during_sleep = SleepConfig::Run;
        config.action_during_debug_halt = HaltConfig::Pause;

        let handle = match Watchdog::try_new::<_, 1>(wdt, config) {
            Ok((_wdt, [handle])) => {
                defmt::info!("Watchdog started ({}s timeout)", timeout_secs);
                Some(handle)
            }
            Err(_) => {
                defmt::error!("Watchdog already active with a different config");
                None
            }
        };

        Self { handle }
    }

    pub fn pet(&mut self) {
        if let Some(handle) = &mut self.handle {
            handle.pet();
        }
    }
}
