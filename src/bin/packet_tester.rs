use hidapi::HidApi;
use std::time::{Duration, Instant};

fn main() {
    let api = HidApi::new().unwrap();
    let mut devs = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != 0x03F0 || info.product_id() != 0x03C0 {
            continue;
        }
        match info.open_device(&api) {
            Ok(d) => devs.push((info.usage_page(), d, true)),
            Err(e) => println!("open {:#06x} failed: {e}", info.usage_page()),
        }
    }
    if devs.is_empty() {
        println!("No device found");
        return;
    }

    let steps = [
        "do nothing",
        "turn headset OFF",
        "turn headset ON",
        "plug in charger",
        "unplug charger",
        "change volume",
        "mute and unmute mic",
    ];
    let start = Instant::now();
    for step in steps {
        println!("\n[{:6.1}s] >>> NOW: {step}", start.elapsed().as_secs_f32());
        let step_start = Instant::now();
        while step_start.elapsed() < Duration::from_secs(15) {
            for (page, dev, alive) in devs.iter_mut() {
                if !*alive {
                    continue;
                }
                let mut buf = [0u8; 65];
                match dev.read_timeout(&mut buf, 20) {
                    Ok(0) => {}
                    Ok(n) => println!(
                        "[{:6.1}s] {:#06x} input: {:02x?}",
                        start.elapsed().as_secs_f32(),
                        page,
                        &buf[..n]
                    ),
                    Err(e) => {
                        println!("{:#06x} read failed: {e}", page);
                        *alive = false;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    println!("\nDone.");
}
