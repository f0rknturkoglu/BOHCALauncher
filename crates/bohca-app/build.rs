use std::{env, fs, io, path::PathBuf};
fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let out = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("Missing Cargo OUT_DIR"))?,
    );
    // Original code-drawn bundle mark, encoded as a single 32x32 BGRA Windows icon.
    let size = 32usize;
    let mut pixels = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let i = ((size - 1 - y) * size + x) * 4;
            let bundle = (7..25).contains(&x) && (8..25).contains(&y);
            let ribbon = (14..18).contains(&x) || (14..18).contains(&y);
            let color = if bundle {
                if ribbon {
                    [24, 28, 34, 255]
                } else {
                    [95, 184, 225, 255]
                }
            } else {
                [24, 28, 34, 255]
            };
            pixels[i..i + 4].copy_from_slice(&color);
        }
    }
    let image_size = 40 + pixels.len() + size * 4;
    let mut ico = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
    ico.extend_from_slice(&(image_size as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    for value in [
        40u32,
        32,
        64,
        0x0020_0001,
        0,
        (pixels.len() as u32),
        0,
        0,
        0,
        0,
    ] {
        ico.extend_from_slice(&value.to_le_bytes());
    }
    ico.extend(pixels);
    ico.extend(vec![0; size * 4]);
    let icon = out.join("bohca.ico");
    fs::write(&icon, ico)?;
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(icon.to_string_lossy().as_ref());
    resource
        .set("ProductName", "BOHCA Launcher")
        .set(
            "FileDescription",
            "BOHCA Launcher — All your games. One bundle.",
        )
        .set("OriginalFilename", "bohca.exe")
        .set("LegalCopyright", "Copyright BOHCA contributors");
    resource.compile()
}
