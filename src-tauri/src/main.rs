#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some(ae5_studio_lib::SET_EQ) {
        if let Err(e) = ae5_studio_lib::set_stored_soft_eq() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    ae5_studio_lib::run()
}
