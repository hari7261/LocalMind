#[cfg(target_os = "android")]
fn main() {
    localmind_android::run()
}

#[cfg(not(target_os = "android"))]
fn main() {
    eprintln!("Build the Android application with the Tauri Android CLI");
}
