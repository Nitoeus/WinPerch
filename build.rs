//! Embeds the icon and version info into the exe.
use std::{env, fs, path::PathBuf};

fn main() {
    // Numbers of the tools' icons are used in `defaults`.
    let icons = [(1, "icon"), (2, "pictures"), (3, "paint"), (4, "calculator"), (5, "clock"), (6, "notes")];
    icons.iter().for_each(|(_, name)| println!("cargo:rerun-if-changed=assets/{name}.ico"));
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let here = env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let rc = format!(
        r#"{icons}
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Nitoeus"
      VALUE "FileDescription", "WinPerch"
      VALUE "ProductName", "WinPerch"
      VALUE "OriginalFilename", "winperch.exe"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "GPL-3.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icons = icons.map(|(n, name)| format!("{n} ICON \"{here}/assets/{name}.ico\"")).join("\n"),
        numbers = version.replace('.', ",")
    );
    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.rc");
    fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_optional().unwrap();
}
