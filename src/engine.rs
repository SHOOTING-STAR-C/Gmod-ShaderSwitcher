use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub type Files = BTreeMap<String, Option<String>>;
pub const SHADER: &str = "bin/win64/game_shader_dx9.dll";
const LIL_ID: &str = "gmod-liltoon";
static SERIAL: AtomicU64 = AtomicU64::new(0);

pub fn error(message: impl Into<String>) -> Box<dyn std::error::Error + Send + Sync> {
    io::Error::other(message.into()).into()
}
pub fn text_hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
fn hash(path: &Path) -> Result<Option<String>> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !f.metadata()?.is_file() {
        return Err(error("目标不是普通文件"));
    }
    let mut sha = Sha256::new();
    let mut buf = [0u8; 128 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(Some(format!("{:x}", sha.finalize())))
}
fn temp_for(path: &Path) -> PathBuf {
    let n = SERIAL.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("switch-{}-{n}.tmp", std::process::id()))
}
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_for(path);
    let result = (|| -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
fn safe(root: &Path, key: &str) -> Result<PathBuf> {
    let rel = Path::new(key);
    if key.is_empty()
        || key.contains(':')
        || rel.components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(error("文件路径无效"));
    }
    let path = root.join(rel);
    let mut cursor = Some(path.as_path());
    while let Some(p) = cursor {
        match fs::symlink_metadata(p) {
            Ok(m) if m.file_attributes() & 0x400 != 0 => {
                return Err(error(format!("不支持链接目录：{}", p.display())));
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        if p == root {
            return Ok(path);
        }
        cursor = p.parent();
    }
    Err(error("文件路径超出游戏目录"))
}
fn key_valid(key: &str) -> bool {
    if key.contains('\\')
        || key.contains(':')
        || key
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return false;
    }
    let bin = key
        .strip_prefix("bin/win64/")
        .is_some_and(|s| !s.contains('/') && (s.ends_with(".dll") || s.ends_with(".mtz")));
    bin || [
        "garrysmod/shaders/",
        "garrysmod/addons/",
        "garrysmod/materials/",
        "garrysmod/lua/",
    ]
    .iter()
    .any(|p| key.starts_with(p))
}
fn validate(files: &Files) -> Result<()> {
    for (key, value) in files {
        if !key_valid(key)
            || value.as_ref().is_some_and(|v| {
                v.len() != 64
                    || !v
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            })
        {
            return Err(error(format!("配置记录无效：{key}")));
        }
    }
    Ok(())
}
fn normalize(files: &mut Files) -> Result<()> {
    let mut result = Files::new();
    for (key, value) in std::mem::take(files) {
        let key = key.replace('\\', "/").to_lowercase();
        if let Some(previous) = result.insert(key.clone(), value.clone()) {
            if previous != value {
                return Err(error(format!("资源路径重复：{key}")));
            }
        }
    }
    validate(&result)?;
    *files = result;
    Ok(())
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VersionInfo {
    pub id: String,
    pub label: String,
    pub files: Files,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub versions: Vec<VersionInfo>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct State {
    pub baseline: Files,
    pub profiles: Vec<Profile>,
    pub previous: Option<Files>,
    pub before: Option<Files>,
    pub after: Option<Files>,
    pub active_version: Option<String>,
}
#[derive(Deserialize)]
struct Receipt {
    version: String,
    files: Files,
}
pub fn game_root(path: &Path) -> bool {
    path.join("garrysmod/gameinfo.txt").is_file() && path.join("bin/win64").is_dir()
}
pub fn app_dir() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(|| error("找不到用户数据目录"))?)
            .join("ShaderSwitcher"),
    )
}
pub fn id() -> String {
    format!(
        "{:x}",
        Sha256::digest(
            format!(
                "{}:{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            )
            .as_bytes()
        )
    )
}
pub struct Engine {
    pub root: PathBuf,
    dir: PathBuf,
    pub state: State,
}
impl Engine {
    pub fn open(root: PathBuf) -> Result<Self> {
        let root = std::path::absolute(root)?;
        if !game_root(&root) {
            return Err(error("请选择 GMod 游戏目录"));
        }
        safe(&root, SHADER)?;
        let dir = app_dir()?.join(text_hash(
            &root
                .to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_uppercase(),
        ));
        fs::create_dir_all(&dir)?;
        let path = dir.join("state.json");
        let mut state: State = if path.is_file() {
            serde_json::from_slice(&fs::read(path)?)?
        } else {
            State::default()
        };
        normalize(&mut state.baseline)?;
        for p in &mut state.profiles {
            for v in &mut p.versions {
                normalize(&mut v.files)?;
            }
        }
        for files in [&mut state.previous, &mut state.before, &mut state.after]
            .into_iter()
            .flatten()
        {
            normalize(files)?;
        }
        let mut engine = Self { root, dir, state };
        if engine.pending() {
            engine
                .recover()
                .map_err(|e| error(format!("上次切换未完成，自动恢复失败：{e}")))?;
        }
        let _ = engine.discover_lil();
        Ok(engine)
    }
    fn save(&self) -> Result<()> {
        atomic_write(
            &self.dir.join("state.json"),
            &serde_json::to_vec_pretty(&self.state)?,
        )
    }
    fn blob(&self, h: &str) -> PathBuf {
        self.dir.join("blobs").join(h)
    }
    fn store(&self, source: &Path, h: &str) -> Result<()> {
        let dest = self.blob(h);
        if dest.is_file() {
            if hash(&dest)?.as_deref() != Some(h) {
                return Err(error("备份文件损坏"));
            }
            return Ok(());
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        let temp = temp_for(&dest);
        let result = (|| -> Result<()> {
            fs::copy(source, &temp)?;
            if hash(&temp)?.as_deref() != Some(h) {
                return Err(error("复制时文件发生变化"));
            }
            fs::rename(&temp, &dest)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    fn snapshot(&self, keys: impl IntoIterator<Item = String>) -> Result<Files> {
        let mut files = Files::new();
        let keys: std::collections::BTreeSet<_> = keys.into_iter().collect();
        for key in keys {
            if !key_valid(&key) {
                return Err(error(format!("不支持的路径：{key}")));
            }
            let path = safe(&self.root, &key)?;
            let h = hash(&path)?;
            if let Some(ref h) = h {
                self.store(&path, h)?;
            }
            files.insert(key, h);
        }
        Ok(files)
    }
    fn effective(&self, files: &Files) -> Files {
        let mut result = self.state.baseline.clone();
        result.extend(files.clone());
        result
    }
    fn matches(&self, files: &Files) -> Result<bool> {
        for (key, h) in files {
            if hash(&safe(&self.root, key)?)? != *h {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub fn pending(&self) -> bool {
        self.state.before.is_some()
    }
    pub fn current(&self) -> Result<Option<String>> {
        let dll = hash(&safe(&self.root, SHADER)?)?;
        if dll.is_none() {
            return Ok(None);
        }
        let mut found = Vec::new();
        for p in &self.state.profiles {
            for v in &p.versions {
                if v.files.get(SHADER) == Some(&dll) && self.matches(&self.effective(&v.files))? {
                    found.push(v.id.clone());
                }
            }
        }
        if let Some(id) = &self.state.active_version {
            if found.contains(id) {
                return Ok(Some(id.clone()));
            }
        }
        Ok(if found.len() == 1 { found.pop() } else { None })
    }
    fn discover_lil(&mut self) -> Result<()> {
        let path = safe(&self.root, "artifacts/Gmod-lilToon/installed.json")?;
        if !path.is_file() {
            return Ok(());
        }
        let receipt: Receipt = serde_json::from_slice(&fs::read(path)?)?;
        let files: Files = receipt
            .files
            .into_iter()
            .map(|(k, v)| (k.to_lowercase(), v))
            .collect();
        validate(&files)?;
        if receipt.version.is_empty()
            || files.get(SHADER).and_then(|v| v.as_ref()).is_none()
            || !self.matches(&files)?
        {
            return Ok(());
        }
        for (k, h) in &files {
            if let Some(h) = h {
                self.store(&safe(&self.root, k)?, h)?;
            }
        }
        let index = self
            .state
            .profiles
            .iter()
            .position(|p| p.id == LIL_ID || p.name.eq_ignore_ascii_case("Gmod-lilToon"));
        let idx = match index {
            Some(i) => i,
            None => {
                self.state.profiles.push(Profile {
                    id: LIL_ID.into(),
                    name: "Gmod-lilToon".into(),
                    versions: vec![],
                });
                self.state.profiles.len() - 1
            }
        };
        let profile = &mut self.state.profiles[idx];
        profile.id = LIL_ID.into();
        let version_id = if let Some(v) = profile.versions.iter().find(|v| v.files == files) {
            v.id.clone()
        } else {
            let mut label = receipt.version;
            if profile.versions.iter().any(|v| v.label == label) {
                label.push_str(&format!(" ({})", &files[SHADER].as_ref().unwrap()[..8]));
            }
            let id = id();
            profile.versions.push(VersionInfo {
                id: id.clone(),
                label,
                files: files.clone(),
            });
            id
        };
        for (k, h) in files {
            self.state.baseline.entry(k).or_insert(h);
        }
        self.state.active_version = Some(version_id);
        self.save()
    }
    pub fn resource_keys(&self, paths: Vec<PathBuf>) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        for path in paths {
            let relative = path
                .strip_prefix(&self.root)
                .map_err(|_| error("资源必须位于游戏目录内"))?
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase();
            let full = safe(&self.root, &relative)?;
            if full.is_file() {
                if !key_valid(&relative) {
                    return Err(error("请选择着色器资源文件"));
                }
                keys.push(relative);
            } else if full.is_dir()
                && [
                    "garrysmod/shaders",
                    "garrysmod/addons",
                    "garrysmod/materials",
                    "garrysmod/lua",
                ]
                .iter()
                .any(|p| relative == *p || relative.starts_with(&format!("{p}/")))
            {
                let mut queue = vec![(full, relative)];
                while let Some((dir, prefix)) = queue.pop() {
                    for entry in fs::read_dir(dir)? {
                        let entry = entry?;
                        let meta = fs::symlink_metadata(entry.path())?;
                        if meta.file_attributes() & 0x400 != 0 {
                            return Err(error("资源包含链接目录"));
                        }
                        let key = format!(
                            "{}/{}",
                            prefix,
                            entry.file_name().to_string_lossy().to_lowercase()
                        );
                        if meta.is_dir() {
                            queue.push((entry.path(), key));
                        } else if key_valid(&key) {
                            keys.push(key);
                        }
                    }
                }
            } else {
                return Err(error("请选择游戏内的着色器资源"));
            }
        }
        Ok(keys)
    }
    pub fn add(
        &mut self,
        name: String,
        label: String,
        existing: Option<&str>,
        package: Option<&Path>,
        extras: Vec<String>,
    ) -> Result<()> {
        if self.pending() {
            return Err(error("上次切换没有完成，请重新打开切换器"));
        }
        if name.trim().is_empty() || label.trim().is_empty() {
            return Err(error("请填写名称和版本"));
        }
        let index = existing.and_then(|id| self.state.profiles.iter().position(|p| p.id == id));
        if let Some(i) = index {
            if self.state.profiles[i]
                .versions
                .iter()
                .any(|v| v.label == label)
            {
                return Err(error("这个版本名已经存在"));
            }
        } else if self
            .state
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&name))
        {
            return Err(error("这个着色器名称已经存在，请添加新版"));
        }
        let files = if let Some(source) = package {
            if game_root(source) {
                return Err(error("请选择只包含着色器文件的解压目录"));
            }
            let mut files = Files::new();
            for sub in [
                "bin/win64",
                "garrysmod/shaders",
                "garrysmod/addons",
                "garrysmod/materials",
                "garrysmod/lua",
            ] {
                let folder = safe(source, sub)?;
                if !folder.is_dir() {
                    continue;
                }
                let mut queue = vec![folder];
                while let Some(dir) = queue.pop() {
                    for entry in fs::read_dir(dir)? {
                        let entry = entry?;
                        let path = entry.path();
                        let meta = fs::symlink_metadata(&path)?;
                        if meta.file_attributes() & 0x400 != 0 {
                            return Err(error("导入目录包含链接"));
                        }
                        if meta.is_dir() {
                            if sub != "bin/win64" {
                                queue.push(path);
                            }
                            continue;
                        }
                        let key = path
                            .strip_prefix(source)?
                            .to_string_lossy()
                            .replace('\\', "/")
                            .to_lowercase();
                        if !key_valid(&key) {
                            continue;
                        }
                        let h = hash(&path)?.ok_or_else(|| error("文件不存在"))?;
                        self.store(&path, &h)?;
                        files.insert(key, Some(h));
                    }
                }
            }
            files
        } else {
            let keys = self
                .state
                .baseline
                .keys()
                .cloned()
                .chain(
                    self.state
                        .profiles
                        .iter()
                        .flat_map(|p| p.versions.iter())
                        .flat_map(|v| v.files.keys().cloned()),
                )
                .chain(extras)
                .chain([SHADER.to_owned()]);
            self.snapshot(keys)?
        };
        if files.get(SHADER).and_then(|v| v.as_ref()).is_none() {
            return Err(error("文件夹中缺少着色器 DLL"));
        }
        if package.is_none() {
            for (k, h) in &files {
                self.state.baseline.entry(k.clone()).or_insert(h.clone());
            }
        }
        let version = VersionInfo {
            id: id(),
            label,
            files,
        };
        if let Some(i) = index {
            self.state.profiles[i].versions.push(version);
        } else {
            self.state.profiles.push(Profile {
                id: id(),
                name,
                versions: vec![version],
            });
        }
        self.save()
    }
    fn set_file(
        &self,
        key: &str,
        expected: &Option<String>,
        desired: &Option<String>,
    ) -> Result<()> {
        if !key_valid(key) {
            return Err(error("资源路径无效"));
        }
        let dest = safe(&self.root, key)?;
        if hash(&dest)? != *expected {
            return Err(error(format!("文件已变化：{key}")));
        }
        if expected == desired {
            return Ok(());
        }
        let Some(h) = desired else {
            fs::remove_file(dest)?;
            return Ok(());
        };
        let blob = self.blob(h);
        if hash(&blob)?.as_ref() != Some(h) {
            return Err(error(format!("备份缺失：{key}")));
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        let temp = temp_for(&dest);
        let result = (|| -> Result<()> {
            fs::copy(blob, &temp)?;
            if hash(&temp)?.as_ref() != Some(h) || hash(&dest)? != *expected {
                return Err(error(format!("文件校验失败：{key}")));
            }
            fs::rename(&temp, dest)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
    fn rollback(&mut self) -> Result<()> {
        let before = self
            .state
            .before
            .clone()
            .ok_or_else(|| error("没有中断记录"))?;
        let after = self
            .state
            .after
            .clone()
            .ok_or_else(|| error("恢复记录不完整"))?;
        if before.len() != after.len() || !before.contains_key(SHADER) {
            return Err(error("恢复记录不完整"));
        }
        let mut live = Files::new();
        for (k, h) in &before {
            let actual = hash(&safe(&self.root, k)?)?;
            if actual != *h && after.get(k) != Some(&actual) {
                return Err(error(format!("文件已被外部修改：{k}")));
            }
            live.insert(k.clone(), actual);
        }
        for key in ordered_keys(&before) {
            self.set_file(&key, &live[&key], &before[&key])?;
        }
        self.state.before = None;
        self.state.after = None;
        self.state.active_version = None;
        self.save()
    }
    pub fn recover(&mut self) -> Result<()> {
        game_stopped()?;
        if self.pending() {
            self.rollback()?;
        }
        Ok(())
    }
    fn apply(&mut self, files: Files, version: Option<String>) -> Result<()> {
        game_stopped()?;
        if self.pending() {
            return Err(error("请先修复上次没有完成的切换"));
        }
        validate(&files)?;
        if files.get(SHADER).and_then(|h| h.as_ref()).is_none() {
            return Err(error("目标缺少着色器 DLL"));
        }
        let new_keys: Vec<_> = files
            .keys()
            .filter(|k| !self.state.baseline.contains_key(*k))
            .cloned()
            .collect();
        let additions = self.snapshot(new_keys)?;
        self.state.baseline.extend(additions);
        let before = self.snapshot(self.state.baseline.keys().cloned())?;
        let after = self.effective(&files);
        for (k, h) in &after {
            if let Some(h) = h {
                if hash(&self.blob(h))?.as_ref() != Some(h) {
                    return Err(error(format!("备份缺失：{k}")));
                }
            }
        }
        self.state.previous = Some(before.clone());
        self.state.before = Some(before.clone());
        self.state.after = Some(after.clone());
        self.save()?;
        let result = (|| -> Result<()> {
            game_stopped()?;
            for key in ordered_keys(&after) {
                self.set_file(&key, &before[&key], &after[&key])?;
            }
            if !self.matches(&after)? {
                return Err(error("切换后校验失败"));
            }
            self.state.active_version = version;
            self.state.before = None;
            self.state.after = None;
            self.save()
        })();
        if let Err(e) = result {
            // Keep the journal in memory if saving the final state failed.
            self.state.before = Some(before);
            self.state.after = Some(after);
            return match self.rollback() {
                Ok(()) => Err(error(format!("切换失败，已恢复原文件：{e}"))),
                Err(r) => Err(error(format!("切换失败，请重新打开切换器恢复：{e}；{r}"))),
            };
        }
        Ok(())
    }
    pub fn switch(&mut self, version: &VersionInfo) -> Result<()> {
        self.apply(version.files.clone(), Some(version.id.clone()))
    }
}
fn ordered_keys(files: &Files) -> Vec<String> {
    files
        .keys()
        .filter(|k| k.as_str() != SHADER)
        .cloned()
        .chain([SHADER.to_owned()])
        .collect()
}
pub fn game_stopped() -> Result<()> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(0x08000000)
        .output()?;
    if !out.status.success() {
        return Err(error("无法确认游戏是否已退出"));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
    for line in text.lines() {
        let name = line.trim_start_matches('"').split('"').next().unwrap_or("");
        if [
            "gmod.exe",
            "gmod_win64.exe",
            "hl2.exe",
            "srcds.exe",
            "gmod_mcore.exe",
        ]
        .contains(&name)
        {
            return Err(error("请先退出 GMod 和本机服务端"));
        }
    }
    Ok(())
}
pub fn release_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim_start_matches('v').split('.');
    let result = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some() {
        None
    } else {
        Some(result)
    }
}
