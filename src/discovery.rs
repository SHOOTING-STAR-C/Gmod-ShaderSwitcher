use crate::engine::{Result, app_dir, game_root};
use regex::Regex;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

pub fn find_root(start: &Path) -> Option<PathBuf> {
    let p = std::path::absolute(start).ok()?;
    let p = if p.is_file() {
        p.parent()?.to_owned()
    } else {
        p
    };
    p.ancestors().find(|p| game_root(p)).map(Path::to_owned)
}
pub fn games() -> Vec<PathBuf> {
    let mut steam = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Ok(key) = RegKey::predef(hive).open_subkey(r"Software\Valve\Steam") {
            for name in ["SteamPath", "InstallPath"] {
                if let Ok(p) = key.get_value::<String, _>(name) {
                    steam.push(PathBuf::from(p));
                }
            }
        }
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(p) = std::env::var_os(var) {
            steam.push(PathBuf::from(p).join("Steam"));
        }
    }
    let mut libraries = steam.clone();
    let paths = Regex::new(r#""(?:path|\d+)"\s*"([^"\r\n]+)""#).unwrap();
    for root in steam {
        if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            for cap in paths.captures_iter(&text) {
                let p = PathBuf::from(cap[1].replace(r"\\", r"\"));
                if p.is_absolute() {
                    libraries.push(p);
                }
            }
        }
    }
    let installdir = Regex::new(r#""installdir"\s*"([^"\\/]+)""#).unwrap();
    let mut found = BTreeSet::new();
    for lib in libraries {
        let folder = fs::read_to_string(lib.join("steamapps/appmanifest_4000.acf"))
            .ok()
            .and_then(|s| installdir.captures(&s).map(|c| c[1].to_owned()))
            .filter(|s| s != "." && s != "..")
            .unwrap_or_else(|| "GarrysMod".into());
        let p = lib.join("steamapps/common").join(folder);
        if game_root(&p) {
            if let Ok(p) = std::path::absolute(p) {
                found.insert(p);
            }
        }
    }
    found.into_iter().collect()
}
pub fn saved_root() -> Option<PathBuf> {
    let p = PathBuf::from(
        fs::read_to_string(app_dir().ok()?.join("game.txt"))
            .ok()?
            .trim(),
    );
    if game_root(&p) { Some(p) } else { None }
}
pub fn save_root(root: &Path) -> Result<()> {
    let dir = app_dir()?;
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("game.txt"), root.to_string_lossy().as_bytes())?;
    Ok(())
}

pub fn open_folder(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(crate::engine::error(format!(
            "目录不存在，请刷新后再试。\n{}",
            path.display()
        )));
    }
    let explorer = PathBuf::from(
        std::env::var_os("SystemRoot")
            .ok_or_else(|| crate::engine::error("找不到 Windows 目录"))?,
    )
    .join("explorer.exe");
    std::process::Command::new(explorer)
        .arg(path)
        .spawn()
        .map_err(|e| {
            crate::engine::error(format!("无法打开这个文件夹。\n{}\n{e}", path.display()))
        })?;
    Ok(())
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}
pub fn latest_release() -> Result<String> {
    let response =
        ureq::get("https://api.github.com/repos/SHOOTING-STAR-C/Gmod-lilToon/releases/latest")
            .set("User-Agent", "ShaderSwitcher")
            .timeout(Duration::from_secs(12))
            .call()?;
    let release: Release = response.into_json()?;
    if release.draft
        || release.prerelease
        || crate::engine::release_version(&release.tag_name).is_none()
    {
        return Err(crate::engine::error("发布信息无效"));
    }
    Ok(release.tag_name)
}
pub fn open_release(tag: &str) -> Result<()> {
    if crate::engine::release_version(tag).is_none() {
        return Err(crate::engine::error("版本号无效"));
    }
    let url = format!("https://github.com/SHOOTING-STAR-C/Gmod-lilToon/releases/tag/{tag}");
    std::process::Command::new("explorer.exe")
        .arg(url)
        .spawn()?;
    Ok(())
}
