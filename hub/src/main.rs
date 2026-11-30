use crate::ble::run_scanner;

mod ble;



#[tokio::main]
async fn main() {
    if let Err(error) = run_scanner().await {
        eprint!("Scanner error: {:?}", error);
    }
}

