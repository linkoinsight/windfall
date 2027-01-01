//! What runs in the page goes along without its remarks and its indentation.
fn main() {
    println!("cargo:rerun-if-changed=src/page.js");
    let s = std::fs::read_to_string("src/page.js").expect("src/page.js");
    let s: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    let to = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("page.js");
    std::fs::write(to, s.join("\n")).expect("page.js");
}
