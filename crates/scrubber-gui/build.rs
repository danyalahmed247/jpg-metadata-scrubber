fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        let pkg_version = env!("CARGO_PKG_VERSION");
        res.set_icon("../../assets/app.ico");
        res.set("ProductName", "JPG Metadata & C2PA Scrubber");
        res.set(
            "FileDescription",
            "Lossless JPEG Metadata & C2PA Content Credentials Scrubber",
        );
        res.set("FileVersion", pkg_version);
        res.set("ProductVersion", pkg_version);
        res.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#,
        );

        // When cross-compiling from Linux/macOS to x86_64-pc-windows-gnu, point winres to MinGW tools.
        if !cfg!(target_os = "windows")
            && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu")
        {
            res.set_windres_path("x86_64-w64-mingw32-windres");
            res.set_ar_path("x86_64-w64-mingw32-ar");
        }

        res.compile().expect("Failed to compile Windows resources");
    }
}
