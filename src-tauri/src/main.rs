#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some(ae5_studio_lib::SET_EQ) {
        if let Err(e) = ae5_studio_lib::set_stored_soft_eq() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ae5_studio_lib::actions::from_command_line(&args) {
        Some(Ok(())) => return,
        Some(Err(e)) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
        None => {}
    }
    // Laeuft die App schon, reicht es, ihr Fenster nach vorn zu holen.
    if ae5_studio_lib::actions::hand_over() {
        return;
    }
    ae5_studio_lib::run()
}
