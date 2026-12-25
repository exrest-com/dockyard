//! Pośrednik do testów. Bez konsoli, tak jak prawdziwy Dockyard.
#![windows_subsystem = "windows"]

fn main() {
    let name = std::env::args().nth(1).expect("nazwa potoku");
    std::process::exit(link::run_proxy_to(&name));
}
