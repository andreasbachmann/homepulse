use tokio::sync::mpsc;

use crate::ble::run_scanner;
use crate::mqtt::run_publisher;

mod ble;
mod mqtt;
mod telemetry;

#[tokio::main]
async fn main() {
    let (sender, receiver) = mpsc::channel(32);
    tokio::select! {
        result = run_scanner(sender) => {
            if let Err(error) = result {
                eprintln!("BLE scanner error: {error}");
            }
        }
        result = run_publisher(receiver) => {
            if let Err(error) = result {
                eprintln!("MQTT publisher error: {error}");
            }
        }
    }
}
