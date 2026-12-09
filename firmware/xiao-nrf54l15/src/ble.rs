use embassy_executor::Spawner;
use embassy_nrf::cracen::Cracen;
use embassy_nrf::gpio::{Level, Output, OutputDrive};
use embassy_nrf::peripherals::{CRACEN, P2_03, P2_05};
use embassy_nrf::{Peri, bind_interrupts};
use embassy_time::{Duration, Timer};
use nrf_mpsl::{self as mpsl, MultiprotocolServiceLayer};
use nrf_sdc::{self as sdc, SoftdeviceController, mpsl::raw::mpsl_clock_lfclk_cfg_t};
use static_cell::StaticCell;
use trouble_host::prelude::*;

const DEVICE_ADDRESS: [u8; 6] = [0x01, 0x00, 0x00, 0x00, 0xFF, 0xCA];
const BROADCAST_INTERVAL: Duration = Duration::from_millis(100);
const BROADCAST_DURATION: Duration = Duration::from_millis(350);
const CONTROLLER_MEMORY_BYTES: usize = 1112;
const ANTENNA_SETTLING_TIME: Duration = Duration::from_micros(50);
const TX_POWER_DBM: i8 = 8;

type BleStack = Stack<'static, SoftdeviceController<'static>, DefaultPacketPool>;
type BlePeripheral = Peripheral<'static, SoftdeviceController<'static>, DefaultPacketPool>;
type BleRunner = Runner<'static, SoftdeviceController<'static>, DefaultPacketPool>;

bind_interrupts!(struct Irqs {
    CLOCK_POWER => mpsl::ClockInterruptHandler;
    RADIO_0 => mpsl::HighPrioInterruptHandler;
    TIMER10 => mpsl::HighPrioInterruptHandler;
    GRTC_3 => mpsl:: HighPrioInterruptHandler;
    EGU10 => mpsl::LowPrioInterruptHandler;
});

#[derive(Debug, defmt::Format)]
pub enum BleError {
    RadioClockInit(mpsl::Error),
    SDControllerInit(mpsl::Error),
    TaskSpawn(embassy_executor::SpawnError),
    PacketEncoding,
    AdvertiseStart(BleHostError<sdc::Error>),
}

pub enum Antenna {
    Onboard,
    #[allow(dead_code)]
    External,
}

pub struct BleBroadcaster {
    peripheral: BlePeripheral,
    antenna: Antenna,
    antenna_power: Output<'static>,
    antenna_select: Output<'static>,
}
impl BleBroadcaster {
    pub fn new(
        spawner: Spawner,
        antenna: Antenna,
        antenna_power: Peri<'static, P2_03>,
        antenna_select: Peri<'static, P2_05>,
        mpsl_peripherals: mpsl::Peripherals<'static>,
        sdc_peripherals: sdc::Peripherals<'static>,
        cracen: Peri<'static, CRACEN>,
    ) -> Result<Self, BleError> {
        let mpsl = start_radio_clock(spawner, mpsl_peripherals)?;
        let sdc = start_ble_controller(sdc_peripherals, cracen, mpsl)?;
        let peripheral = start_ble_host(spawner, sdc)?;
        let antenna_power = Output::new(antenna_power, Level::Low, OutputDrive::Standard);
        let antenna_select = Output::new(antenna_select, Level::Low, OutputDrive::Standard);
        Ok(Self {
            peripheral,
            antenna,
            antenna_power,
            antenna_select,
        })
    }

    pub async fn broadcast(&mut self, bthome_packet: &[u8; 18]) -> Result<(), BleError> {
        let Some((adv_data, len)) = encode_ble_packet(bthome_packet) else {
            return Err(BleError::PacketEncoding);
        };
        let params = AdvertisementParameters {
            interval_min: BROADCAST_INTERVAL,
            interval_max: BROADCAST_INTERVAL,
            ..Default::default()
        };
        self.enable_antenna();
        Timer::after(ANTENNA_SETTLING_TIME).await;
        let result = self
            .peripheral
            .advertise(
                &params,
                Advertisement::NonconnectableNonscannableUndirected {
                    adv_data: &adv_data[..len],
                },
            )
            .await
            .map_err(BleError::AdvertiseStart);
        let outcome = match result {
            Ok(advertiser) => {
                Timer::after(BROADCAST_DURATION).await;
                drop(advertiser);
                Ok(())
            }
            Err(error) => Err(error),
        };
        self.disable_antenna();
        outcome
    }

    fn enable_antenna(&mut self) {
        self.antenna_power.set_high();
        match self.antenna {
            Antenna::Onboard => self.antenna_select.set_low(),
            Antenna::External => self.antenna_select.set_high(),
        }
    }

    fn disable_antenna(&mut self) {
        self.antenna_select.set_low();
        self.antenna_power.set_low();
    }
}

fn start_radio_clock(
    spawner: Spawner,
    radio_peripherals: mpsl::Peripherals<'static>,
) -> Result<&'static MultiprotocolServiceLayer<'static>, BleError> {
    let lfclk_cfg = mpsl_clock_lfclk_cfg_t {
        source: mpsl::raw::MPSL_CLOCK_LF_SRC_XTAL as u8,
        rc_ctiv: 0,
        rc_temp_ctiv: 0,
        accuracy_ppm: 50,
        skip_wait_lfclk_started: false,
    };

    static MPSL: StaticCell<MultiprotocolServiceLayer<'static>> = StaticCell::new();
    let layer = mpsl::MultiprotocolServiceLayer::new(radio_peripherals, Irqs, lfclk_cfg)
        .map_err(BleError::RadioClockInit)?;
    let mpsl = MPSL.init(layer);
    spawner.spawn(mpsl_task(mpsl).map_err(BleError::TaskSpawn)?);
    Ok(mpsl)
}

fn start_ble_controller(
    sdc_peripherals: sdc::Peripherals<'static>,
    cracen: Peri<'static, CRACEN>,
    mpsl: &'static MultiprotocolServiceLayer<'static>,
) -> Result<SoftdeviceController<'static>, BleError> {
    static RNG: StaticCell<Cracen<'static, embassy_nrf::mode::Blocking>> = StaticCell::new();
    let rng = RNG.init(Cracen::new_blocking(cracen));

    static SD_CONTROLLER_MEMORY: StaticCell<sdc::Mem<CONTROLLER_MEMORY_BYTES>> = StaticCell::new();
    let sd_controller_memory = SD_CONTROLLER_MEMORY.init(sdc::Mem::new());

    sdc::Builder::new()
        .map_err(BleError::SDControllerInit)?
        .default_tx_power(TX_POWER_DBM)
        .map_err(BleError::SDControllerInit)?
        .support_adv()
        .build(sdc_peripherals, rng, mpsl, sd_controller_memory)
        .map_err(BleError::SDControllerInit)
}

fn start_ble_host(
    spawner: Spawner,
    sdc: SoftdeviceController<'static>,
) -> Result<BlePeripheral, BleError> {
    let address = Address::random(DEVICE_ADDRESS);
    static RESOURCES: StaticCell<HostResources<DefaultPacketPool, 0, 0>> = StaticCell::new();
    let resources = RESOURCES.init(HostResources::new());
    static STACK: StaticCell<BleStack> = StaticCell::new();
    let stack = STACK.init(
        trouble_host::new(sdc, resources)
            .set_random_address(address)
            .build(),
    );
    let runner = stack.runner();
    spawner.spawn(ble_task(runner).map_err(BleError::TaskSpawn)?);
    Ok(stack.peripheral())
}

fn encode_ble_packet(bthome_packet: &[u8; 18]) -> Option<([u8; 31], usize)> {
    let mut adv_data = [0u8; 31];
    let len = AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::ServiceData16 {
                uuid: [bthome_packet[0], bthome_packet[1]],
                data: &bthome_packet[2..],
            },
        ],
        &mut adv_data,
    )
    .ok()?;
    Some((adv_data, len))
}

#[embassy_executor::task]
async fn ble_task(mut runner: BleRunner) {
    if let Err(e) = runner.run().await {
        defmt::error!("BLE runner exited: {:?}", e);
    }
}

#[embassy_executor::task]
async fn mpsl_task(mpsl: &'static MultiprotocolServiceLayer<'static>) -> ! {
    mpsl.run().await
}
