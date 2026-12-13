use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    slint_build::compile("ui/app.slint").expect("compile Slint UI");
    windows_resources();
    // B-27: Windows N / KN have no mfplat.dll until the Media Feature Pack
    // is installed. A normal import would stop the loader before ZenLink
    // runs; delay-loaded, ZenLink starts and explains instead
    // (zenlink_video::media_foundation_present guards every call).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:mfplat.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}

/// The exe's icon and version (Explorer, taskbar, OBS window list).
///
/// MSVC builds use `rc.exe` from the Windows SDK and link the `.res` it
/// writes. GNU builds (the toolchain this checkout uses, see docs/BUILD.md)
/// have no `rc.exe`, so `windres` from MinGW-w64 does the same job and is
/// linked as a COFF object instead.
fn windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest.join("../../ZenshiroDev/resources/assets/zenlink.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let Some(rc) = (if gnu { find_windres() } else { find_rc() }) else {
        let tool = if gnu { "windres.exe" } else { "rc.exe" };
        println!("cargo:warning={tool} not found: ZenLink.exe is built without an icon");
        return;
    };
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut nums: Vec<String> = ver
        .split(['.', '-'])
        .take(3)
        .map(|s| s.parse::<u16>().unwrap_or(0).to_string())
        .collect();
    nums.resize(4, "0".into());
    let nums = nums.join(",");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_file = out.join("zenlink.rc");
    let icon_path = std::fs::canonicalize(&icon)
        .unwrap_or(icon)
        .display()
        .to_string()
        .replace("\\\\?\\", "");
    // rc.exe wants backslashes escaped; windres (and its preprocessor) want
    // them plain and are happier with forward slashes.
    let icon_path = if gnu {
        icon_path.replace('\\', "/")
    } else {
        icon_path.replace('\\', "\\\\")
    };
    std::fs::write(
        &rc_file,
        format!(
            r#"1 ICON "{icon_path}"
1 VERSIONINFO
FILEVERSION {nums}
PRODUCTVERSION {nums}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Zenvy Zenshiro"
      VALUE "FileDescription", "ZenLink - iPhone, iPad and Android mirroring for Windows"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "ZenLink"
      VALUE "LegalCopyright", "Copyright (C) 2026 Zenvy Zenshiro. GPL-3.0-or-later."
      VALUE "OriginalFilename", "ZenLink.exe"
      VALUE "ProductName", "ZenLink"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    if gnu {
        // A COFF object, because GNU ld cannot take an MSVC `.res`.
        let obj = out.join("zenlink-res.o");
        let ok = Command::new(&rc)
            .arg("--include-dir")
            .arg(&out)
            .arg("-i")
            .arg(&rc_file)
            .arg("-o")
            .arg(&obj)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        } else {
            println!("cargo:warning=windres.exe failed: ZenLink.exe is built without an icon");
        }
        return;
    }
    let res = out.join("zenlink.res");
    let ok = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&rc_file)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=rc.exe failed: ZenLink.exe is built without an icon");
    }
}

/// `RC` (an explicit path) wins, then the MSYS2 MinGW-w64 copy this checkout
/// builds with, then whatever is on `PATH`.
fn find_windres() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RC")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let known = Path::new(r"C:\msys64\mingw64\bin\windres.exe");
    if known.is_file() {
        return Some(known.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join("windres.exe"))
        .find(|p| p.is_file())
}

fn find_rc() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("RC")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
        .ok()?
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.pop()
}
