//! The icon, the version and the manifest, written as a resource file by ourselves: the linker takes it as it is, and nobody needs Visual Studio's compiler.
use std::path::Path;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly manifestVersion="1.0" xmlns="urn:schemas-microsoft-com:asm.v1">
  <assemblyIdentity version="1.0.0.0" name="Windfall"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#;

fn put(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    for v in [data.len() as u32, 32] { out.extend(v.to_le_bytes()); }
    for v in [0xFFFF, kind, 0xFFFF, name] { out.extend(v.to_le_bytes()); }
    out.extend(0u32.to_le_bytes());
    // Can be moved and thrown away; English of the United States, which every Windows finds.
    for v in if kind == 0 { [0u16, 0] } else { [0x1030, 0x0409] } { out.extend(v.to_le_bytes()); }
    out.extend([0u8; 8]);
    out.extend(data);
    while out.len() % 4 != 0 { out.push(0); }
}

/// A piece of the version: its length, that of its value, what the value is, its name, the value, and what lies in it. Each begins at a fourth byte.
fn piece(name: &str, value: &[u8], letters: Option<usize>, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 2];
    b.extend((letters.unwrap_or(value.len()) as u16).to_le_bytes());
    b.extend((letters.is_some() as u16).to_le_bytes());
    b.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    while b.len() % 4 != 0 { b.push(0); }
    b.extend(value);
    for i in inside { while b.len() % 4 != 0 { b.push(0); } b.extend(i); }
    let n = (b.len() as u16).to_le_bytes();
    b[..2].copy_from_slice(&n);
    b
}
fn text(name: &str, value: &str) -> Vec<u8> { let v: Vec<u16> = value.encode_utf16().chain([0]).collect(); piece(name, &v.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>(), Some(v.len()), &[]) }

fn main() {
    println!("cargo:rerun-if-changed=res/windfall.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut out = Vec::new();
    put(&mut out, 0, 0, &[]);

    let ico = std::fs::read("res/windfall.ico").expect("the icon");
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let e = &ico[6 + i as usize * 16..][..16];
        let (size, at) = (u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize, u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize);
        put(&mut out, 3, i + 1, &ico[at..at + size]);
        group.extend(&e[..12]);
        group.extend((i + 1).to_le_bytes());
    }
    put(&mut out, 14, 1, &group);

    let mut n = version.split(['.', '-']).map(|p| p.parse::<u16>().unwrap_or(0)).chain([0, 0, 0]);
    let (a, b, c) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let mut fixed = Vec::new();
    for v in [0xFEEF_04BD_u32, 0x10000, (a as u32) << 16 | b as u32, (c as u32) << 16, (a as u32) << 16 | b as u32, (c as u32) << 16, 0x3F, 0, 0x40004, 1, 0, 0, 0] { fixed.extend(v.to_le_bytes()); }
    let strings = piece("040904B0", &[], Some(0), &[text("CompanyName", "Windfall"), text("FileDescription", "Windfall"), text("FileVersion", &version), text("InternalName", "Windfall"), text("LegalCopyright", "MIT licence"), text("OriginalFilename", "Windfall.exe"), text("ProductName", "Windfall"), text("ProductVersion", &version)]);
    let known = piece("Translation", &[0x09, 0x04, 0xB0, 0x04], None, &[]);
    put(&mut out, 16, 1, &piece("VS_VERSION_INFO", &fixed, None, &[piece("StringFileInfo", &[], Some(0), &[strings]), piece("VarFileInfo", &[], Some(0), &[known])]));
    put(&mut out, 24, 1, MANIFEST.as_bytes());

    let at = Path::new(&std::env::var("OUT_DIR").expect("a place to write")).join("windfall.res");
    std::fs::write(&at, out).expect("the resources");
    println!("cargo:rustc-link-arg-bins={}", at.display());

    // Libraries of Windows that only some of our lives need, and those not in their first moment: the door for other apps is there in a third less time without them.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        for d in ["wintrust", "crypt32", "ole32", "oleaut32", "version", "bcrypt", "advapi32", "d2d1", "dwrite", "d3d11", "dxgi", "dcomp", "winhttp", "ws2_32", "uiautomationcore", "gdi32", "dwmapi", "comctl32", "shlwapi", "mfplat", "mfreadwrite", "windowscodecs"] { println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{d}.dll"); }
    }
}
