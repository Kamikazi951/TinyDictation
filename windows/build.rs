//! Puts the icon and the program's name into the .exe, where Windows looks for them.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new().set_icon("assets/icon.ico").set("ProductName", "TinyDictation").set("FileDescription", "TinyDictation").compile().expect("icon");
}
