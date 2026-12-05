fn main() {
    println!("cargo:rerun-if-changed=assets/app_icon.ico");
    println!("cargo:rerun-if-changed=assets/app_icon.png");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let mut res = winres::WindowsResource::new();
        if cfg!(unix) {
            res.set_windres_path("x86_64-w64-mingw32-windres");
            res.set_ar_path("x86_64-w64-mingw32-ar");
        }
        if std::path::Path::new("assets/app_icon.ico").exists() {
            res.set_icon("assets/app_icon.ico");
        }
        res.set("ProductName", "FFmpeg Studio (Open Source Rust Edition)");
        res.set(
            "FileDescription",
            "FFmpeg Studio - Open Source Video, Audio & GIF Converter by ManhLuu",
        );
        res.set("CompanyName", "ManhLuu (github.com/manhokok)");
        res.set(
            "LegalCopyright",
            "Copyright (C) 2026 ManhLuu - MIT Open Source (github.com/manhokok)",
        );
        res.set("OriginalFilename", "FFmpegStudio.exe");
        res.set(
            "Comments",
            "Open Source: https://github.com/manhokok | Telegram: @FumiMitsu | PayPal: @yanagifumimitsu",
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres skipped: {e}");
        }
    }
}
