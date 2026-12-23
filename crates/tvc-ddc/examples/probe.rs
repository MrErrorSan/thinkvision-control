//! Read-only smoke test: lists the attached displays, then for each one (or those whose name or id contains
//! NAME) connects and prints its capabilities, brightness, contrast and input. Never writes.
//! `cargo run -p tvc-ddc --example probe [NAME]`

fn main() {
    let filter = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    let displays = tvc_ddc::displays();
    for d in &displays {
        let place = if d.built_in { "built-in" } else { d.connection.label() };
        println!("{} [{}] {} {place} {}", d.name, d.edid_id, d.id, d.path);
    }
    let chosen = |d: &&tvc_core::display::DisplayInfo| {
        d.name.to_lowercase().contains(&filter) || d.id.to_lowercase().contains(&filter)
    };
    for d in displays.iter().filter(chosen) {
        println!("\n== {}", d.name);
        let mut link = tvc_ddc::open(d);
        let start = std::time::Instant::now();
        if let Err(failure) = link.connect() {
            println!("connect: {failure:?}");
            continue;
        }
        println!("connect: ok ({} ms)", start.elapsed().as_millis());
        match link.capabilities() {
            Ok(caps) => println!("capabilities ({} chars): {caps}", caps.len()),
            Err(e) => println!("capabilities: {e:?}"),
        }
        for code in [0x10u8, 0x12, 0x60] {
            match link.read(code) {
                Ok(r) => println!("0x{code:02X}: current {} max {}", r.current, r.max),
                Err(e) => println!("0x{code:02X}: {e:?}"),
            }
        }
        link.disconnect();
    }
}
