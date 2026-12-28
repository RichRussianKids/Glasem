use std::{env, fs, path::PathBuf};

// Render the Glasem mark at build time as a multi-resolution Windows icon.
fn pixel(x: f32, y: f32) -> [u8; 4] {
    let edge = (x.abs() - 0.52).max(0.).hypot((y.abs() - 0.52).max(0.));
    if edge > 0.45 {
        return [0; 4];
    }
    let radius = x.hypot(y);
    let arc = (0.403..0.63).contains(&radius) && (x < 0. || y < -0.32 || y > 0.0);
    let crossbar = (0.0..0.63).contains(&x) && (-0.08..0.129).contains(&y);
    if arc || crossbar {
        return [255, (233. - 20. * y) as u8, (186. - 66. * y) as u8, 255];
    }
    let shine = if edge > 0.43 { 32. } else { 0. };
    let glow = 1. - ((x + 0.65).hypot(y + 0.92) * 0.43).min(1.);
    [
        (43. + glow * 97. + shine) as u8,
        (30. + glow * 77. + shine) as u8,
        (20. + glow * 18. + shine) as u8,
        255,
    ]
}

fn main() {
    println!("cargo:rerun-if-env-changed=TELEGRAM_API_ID");
    println!("cargo:rerun-if-env-changed=TELEGRAM_API_HASH");
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut buffer = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let mask = n.div_ceil(32) * 4 * n;
        buffer.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        buffer.extend((40 + n * n * 4 + mask).to_le_bytes());
        buffer.extend(((6 + 16 * sizes.len() + data.len()) as u32).to_le_bytes());
        for v in [40, n, 2 * n, 0x00200001, 0, 4 * n * n, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut sum = [0u32; 4];
                for i in 0..16 {
                    let coord = |p, k| (p as f32 + (k as f32 + 0.5) / 4.) * 2. / n as f32 - 1.;
                    let c = pixel(coord(x, i % 4), coord(y, i / 4));
                    for j in 0..4 {
                        sum[j] += c[j] as u32;
                    }
                }
                data.extend(sum.map(|v| (v / 16) as u8));
            }
        }
        data.resize(data.len() + mask as usize, 0);
    }
    buffer.extend(data);
    let ico = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Glasem.ico");
    fs::write(&ico, buffer).unwrap();
    winresource::WindowsResource::new()
        .set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency></assembly>"#)
        .set_icon(ico.to_str().unwrap())
        .set("ProductName", "Glasem")
        .set("FileDescription", "Glasem Desktop")
        .set("OriginalFilename", "Glasem.exe")
        .compile()
        .unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
