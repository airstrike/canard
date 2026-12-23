//! Gives the program its icon and its version on Windows, which reads them
//! from the file itself.

fn main() {
    println!("cargo::rerun-if-changed=assets/windows/canard.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/windows/canard.ico")
        // The task manager calls the app by this.
        .set("FileDescription", "Canard")
        .set("ProductName", "Canard")
        .set("OriginalFilename", "Canard.exe")
        .compile()
        .expect("Add the icon and the version to the program");
}
