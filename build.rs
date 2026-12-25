/// Local date of this build as (year, month, day).
#[cfg(windows)]
fn local_date() -> (i64, u32, u32) {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    (t.wYear as i64, t.wMonth as u32, t.wDay as u32)
}

/// Days since 1970-01-01 -> (year, month, day), proleptic Gregorian (Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn build_date() -> (i64, u32, u32) {
    // SOURCE_DATE_EPOCH (UTC seconds) pins the date for reproducible builds.
    if let Some(secs) = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|v| v.parse::<i64>().ok()) {
        return civil_from_days(secs.div_euclid(86_400));
    }
    local_date()
}

fn main() {
    let (y, m, d) = build_date();
    println!("cargo:rustc-env=TIMEWIN_BUILD_DATE={y:04}.{m:02}.{d:02}");

    // Re-run (and so refresh the date) whenever anything that goes into the exe changes.
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "TimeWin")
            .set("FileDescription", "TimeWin - measures time until a program shows its first window")
            .set("CompanyName", "Andrei Pana")
            .set("LegalCopyright", &format!("Copyright (C) {y} Andrei Pana"))
            .set("InternalName", "timewin")
            .set("OriginalFilename", "timewin.exe")
            .set("Comments", "Console tool that times process start until the first visible window")
            .set("FileVersion", &version)
            .set("ProductVersion", &version);
        res.compile().expect("failed to compile Windows resources");
    }
}
