//! Cetak monitor yang tersambung beserta nilai untuk `[island] monitor`.

fn main() {
    for m in island_display::list() {
        println!(
            "{}  {}x{} di ({}, {}){}{}\n  nama: {}\n  monitor = \"{}\"",
            m.device,
            m.width,
            m.height,
            m.left,
            m.top,
            if m.primary { "  [utama]" } else { "" },
            if m.internal { "  [bawaan]" } else { "" },
            if m.name.is_empty() { "-" } else { &m.name },
            m.id
        );
    }
}
