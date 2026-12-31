//! Puts the icon and the program's name into the .exe, where Windows looks for them, and all its texts.
use std::{fs, path::Path};
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=../words");
    let mut files: Vec<_> = fs::read_dir("../words").expect("words").map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    files.sort();
    let mut out = String::from("pub static ALL: &[(&str, &str)] = &[\n");
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        // The web page has its own copy.
        let mut lines: Vec<&str> = text.lines().filter(|l| l.contains('=') && !l.starts_with('#') && !l.starts_with("web.")).collect();
        let name = lines.iter().position(|l| l.starts_with("name=")).unwrap_or_else(|| panic!("{f:?} has no name"));
        lines.swap(0, name);
        out += &format!("({:?}, {:?}),\n", f.file_stem().unwrap().to_str().unwrap(), lines.join("\n"));
    }
    fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("words.rs"), out + "];\n").unwrap();
    winresource::WindowsResource::new().set_icon("assets/icon.ico").set("ProductName", "TinyDictation").set("FileDescription", "TinyDictation").compile().expect("icon");
}
