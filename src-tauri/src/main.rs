#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Mit dem NVIDIA-Treiber bleibt das Fenster unter Wayland sonst leer oder flackert.
    const KEY: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(KEY).is_none() && std::path::Path::new("/proc/driver/nvidia").exists() {
        std::env::set_var(KEY, "1");
    }
    ae5_studio_lib::run()
}
