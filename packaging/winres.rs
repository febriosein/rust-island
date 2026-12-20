// Resource Windows tanpa rc.exe: tulis file .res (ikon + manifest opsional) lalu serahkan ke
// linker MSVC, yang menerima .res sebagai input langsung. Di-`include!` oleh build.rs.
//
// Format .res: entri kosong 32 byte, lalu per resource: header (ukuran data, ukuran header,
// tipe & nama ordinal, versi, flag, bahasa) diikuti data yang dirata 4 byte.

/// Sematkan ikon `ico` (file .ico multi-ukuran) sebagai ikon utama exe, dan `manifest` (XML) bila
/// ada. Hanya untuk target MSVC Windows; di tempat lain tidak melakukan apa-apa.
#[allow(dead_code)]
fn embed_resources(ico: &std::path::Path, manifest: Option<&str>, out_dir: &std::path::Path) {
    println!("cargo:rerun-if-changed={}", ico.display());
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-msvc") {
        return;
    }
    let data = std::fs::read(ico).unwrap_or_else(|e| panic!("ikon {}: {e}", ico.display()));
    let u16_at = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
    let count = u16_at(4) as usize;

    let mut res = Vec::new();
    let entry = |res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, body: &[u8]| {
        res.extend((body.len() as u32).to_le_bytes());
        res.extend(32u32.to_le_bytes());
        res.extend([0xFF, 0xFF]);
        res.extend(kind.to_le_bytes());
        res.extend([0xFF, 0xFF]);
        res.extend(name.to_le_bytes());
        res.extend(0u32.to_le_bytes()); // DataVersion
        res.extend(flags.to_le_bytes());
        res.extend(0x0409u16.to_le_bytes()); // bahasa: en-US (netral untuk ikon)
        res.extend(0u32.to_le_bytes()); // Version
        res.extend(0u32.to_le_bytes()); // Characteristics
        res.extend(body);
        while !res.len().is_multiple_of(4) {
            res.push(0);
        }
    };
    // Entri pembuka kosong.
    res.extend(0u32.to_le_bytes());
    res.extend(32u32.to_le_bytes());
    res.extend([0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    res.extend([0u8; 16]);

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    const RT_MANIFEST: u16 = 24;
    let mut group = Vec::new();
    group.extend(0u16.to_le_bytes());
    group.extend(1u16.to_le_bytes());
    group.extend((count as u16).to_le_bytes());
    for i in 0..count {
        let e = 6 + 16 * i;
        let size = u32_at(e + 8) as usize;
        let offset = u32_at(e + 12) as usize;
        let id = (i + 1) as u16;
        entry(&mut res, RT_ICON, id, 0x1010, &data[offset..offset + size]);
        group.extend(&data[e..e + 8]); // lebar, tinggi, warna, cadangan, bidang, bit
        group.extend((size as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    entry(&mut res, RT_GROUP_ICON, 1, 0x1030, &group);
    if let Some(m) = manifest {
        entry(&mut res, RT_MANIFEST, 1, 0x0030, m.as_bytes());
    }
    let path = out_dir.join("resources.res");
    std::fs::write(&path, res).expect("tulis resources.res");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
