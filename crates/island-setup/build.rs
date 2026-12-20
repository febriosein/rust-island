// Paket installer: file yang dipasang (dikompres oleh packaging\build-dist.ps1) + ikon + manifest.
//
// Tanpa ISLAND_SETUP_PAYLOAD, payload dibiarkan kosong agar `cargo build/test --workspace` tetap
// cepat; installer seperti itu hanya menampilkan pesan bahwa paketnya kosong.
include!("../../packaging/winres.rs");

/// asInvoker: tanpa UAC (Windows menebak exe bernama "setup" butuh admin bila tidak dinyatakan).
/// Per-monitor DPI v2 agar dialog tajam, common controls v6 untuk gaya dialog modern.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="DynamicIsland.Setup" version="1.0.0.0" processorArchitecture="*"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=ISLAND_SETUP_PAYLOAD");
    let payload = match std::env::var_os("ISLAND_SETUP_PAYLOAD") {
        Some(p) => {
            let p = std::path::PathBuf::from(p);
            println!("cargo:rerun-if-changed={}", p.display());
            std::fs::read(&p).unwrap_or_else(|e| panic!("payload {}: {e}", p.display()))
        }
        None => Vec::new(),
    };
    std::fs::write(out.join("payload.bin"), payload).expect("tulis payload.bin");
    embed_resources(&root.join("packaging/island.ico"), Some(MANIFEST), &out);
}
