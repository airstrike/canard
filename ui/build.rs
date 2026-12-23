pub fn main() {
    println!("cargo::rerun-if-changed=assets/fonts/icons.toml");
    iced_lucide::build("assets/fonts/icons.toml").expect("Build icon module");
}
