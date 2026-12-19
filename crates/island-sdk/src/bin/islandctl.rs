//! `islandctl` — kendalikan Dynamic Island dari terminal / skrip.
//!
//! ```text
//! islandctl start build --icon download --title "Build proyek" --progress 0.3 --text 30%
//! islandctl update build --progress 0.8 --text 80%
//! islandctl end build --after 2
//! islandctl alert "Build selesai" --icon check --tint #34C759
//! islandctl listen
//! ```

use std::process::ExitCode;

use island_sdk::{ActivityBuilder, AlertSpec, Client, Error, Priority};

const USAGE: &str = "\
Pemakaian: islandctl <perintah> [opsi]

Perintah:
  ping                         cek island berjalan (versi, protokol, batas)
  start <id> [opsi aktivitas]  mulai / ganti aktivitas
  update <id> [opsi aktivitas] ubah sebagian aktivitas
  end <id> [--after DETIK]     akhiri aktivitas (tampilkan keadaan akhir dulu)
  list                         daftar aktivitas yang hidup
  alert <judul> [--text T] [--icon NAMA] [--image FILE] [--tint #RRGGBB] [--duration DETIK]
  listen                       tampilkan event (tombol, ketuk, disembunyikan, berakhir) sebagai JSON
  send '<json>'                kirim satu baris JSON mentah, cetak jawabannya

Opsi aktivitas:
  --icon NAMA        ikon bawaan (lihat `islandctl ping`)
  --image FILE       gambar PNG/JPEG (maks 256 KB) sebagai ganti ikon
  --title T          judul (tampilan terbuka)
  --subtitle T       subjudul
  --text T           teks di kanan pil (mis. 62%)
  --progress 0..1    bar progress (+ cincin di pil bila tanpa --text)
  --bottom T         teks di bawah
  --button ID:LABEL  tombol (maks 3, boleh diulang)
  --tint #RRGGBB     warna aksen
  --priority low|normal|high
  --ttl DETIK        berakhir sendiri bila tidak di-update (default 3600)

Kode keluar: 0 berhasil, 1 ditolak island, 2 pemakaian salah, 3 island tidak berjalan.";

fn usage(msg: &str) -> ExitCode {
    eprintln!("{msg}\n\n{USAGE}");
    ExitCode::from(2)
}

fn activity(id: &str, args: &[String]) -> Result<ActivityBuilder, String> {
    let mut b = ActivityBuilder::new(id);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{flag} butuh nilai"));
        b = match flag.as_str() {
            "--icon" => b.icon(&value()?),
            "--image" => {
                let path = value()?;
                b.image(&std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?)
            }
            "--title" => b.title(&value()?),
            "--subtitle" => b.subtitle(&value()?),
            "--text" => b.trailing_text(&value()?),
            "--progress" => b.progress(value()?.parse().map_err(|_| "--progress harus angka 0..1")?),
            "--bottom" => b.bottom_text(&value()?),
            "--button" => {
                let v = value()?;
                let (id, label) = v.split_once(':').ok_or("--button memakai format ID:LABEL")?;
                b.button(id, label)
            }
            "--tint" => b.tint(&value()?),
            "--priority" => b.priority(match value()?.as_str() {
                "low" => Priority::Low,
                "normal" => Priority::Normal,
                "high" => Priority::High,
                other => return Err(format!("--priority tidak dikenal: {other}")),
            }),
            "--ttl" => b.ttl(value()?.parse().map_err(|_| "--ttl harus angka")?),
            other => return Err(format!("opsi tidak dikenal: {other}")),
        };
    }
    Ok(b)
}

fn alert(title: &str, args: &[String]) -> Result<AlertSpec, String> {
    let mut a = AlertSpec {
        title: title.into(),
        ..Default::default()
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{flag} butuh nilai"));
        match flag.as_str() {
            "--text" => a.text = Some(value()?),
            "--icon" => a.icon = Some(value()?),
            "--image" => {
                let path = value()?;
                let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
                a.image = Some(island_sdk::encode_base64(&bytes));
            }
            "--tint" => a.tint = Some(value()?),
            "--duration" => a.duration = Some(value()?.parse().map_err(|_| "--duration harus angka")?),
            other => return Err(format!("opsi tidak dikenal: {other}")),
        }
    }
    Ok(a)
}

fn run(args: &[String]) -> Result<ExitCode, Error> {
    let Some(cmd) = args.first() else {
        return Ok(usage("perintah belum diberikan"));
    };
    let rest = &args[1..];
    let needs_id = || rest.first().filter(|a| !a.starts_with("--")).cloned();
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        "ping" => {
            let hello = Client::connect()?.hello()?;
            println!("{}", serde_json::to_string_pretty(&hello).unwrap_or_default());
        }
        "start" | "update" => {
            let Some(id) = needs_id() else {
                return Ok(usage("butuh <id>"));
            };
            let spec = match activity(&id, &rest[1..]) {
                Ok(b) => b.build(),
                Err(e) => return Ok(usage(&e)),
            };
            let mut client = Client::connect()?;
            if cmd == "start" {
                client.start(spec)?;
            } else {
                client.update(spec)?;
            }
        }
        "end" => {
            let Some(id) = needs_id() else {
                return Ok(usage("butuh <id>"));
            };
            let after = match rest.get(1).map(String::as_str) {
                Some("--after") => match rest.get(2).and_then(|v| v.parse().ok()) {
                    Some(v) => v,
                    None => return Ok(usage("--after butuh angka")),
                },
                Some(other) => return Ok(usage(&format!("opsi tidak dikenal: {other}"))),
                None => 0.0,
            };
            Client::connect()?.end(&id, after)?;
        }
        "list" => {
            for id in Client::connect()?.list()? {
                println!("{id}");
            }
        }
        "alert" => {
            let Some(title) = needs_id() else {
                return Ok(usage("butuh <judul>"));
            };
            let spec = match alert(&title, &rest[1..]) {
                Ok(a) => a,
                Err(e) => return Ok(usage(&e)),
            };
            Client::connect()?.alert(spec)?;
        }
        "listen" => {
            let mut client = Client::connect()?;
            client.subscribe()?;
            eprintln!("Menunggu event (Ctrl+C untuk berhenti)…");
            loop {
                let event = client.next_event()?;
                println!("{}", event.to_line().trim_end());
            }
        }
        "send" => {
            let Some(line) = rest.first() else {
                return Ok(usage("butuh '<json>'"));
            };
            let mut client = Client::connect()?;
            client.send_line(line)?;
            println!("{}", client.read_raw()?);
        }
        other => return Ok(usage(&format!("perintah tidak dikenal: {other}"))),
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(Error::Api(e)) => {
            eprintln!("ditolak: {e}");
            ExitCode::from(1)
        }
        Err(e @ Error::Io(_)) => {
            eprintln!("{e}\nApakah island sedang berjalan?");
            ExitCode::from(3)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
