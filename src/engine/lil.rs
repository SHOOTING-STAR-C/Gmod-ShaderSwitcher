//! Interoperate with manage.ps1. Only the recovery journal can address
//! installed.json and disabled/. Neither is an importable shader resource.
use super::*;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
};

pub const LIL_ID: &str = "gmod-liltoon";
pub(super) const RECEIPT: &str = "artifacts/gmod-liltoon/installed.json";
pub(super) const PARK: &str = "artifacts/gmod-liltoon/disabled/";
pub(super) fn fingerprint(files: &Files) -> String {
    text_hash(&serde_json::to_string(files).expect("file map contains only strings"))
}
pub(super) const VERSION: &str = "garrysmod/addons/lilsource_core/gmod-liltoon-version.txt";

pub(super) struct SetupLock(HANDLE);
impl SetupLock {
    pub(super) fn acquire() -> Result<Self> {
        let name: Vec<u16> = r"Local\Gmod-lilToon-Setup"
            .encode_utf16()
            .chain([0])
            .collect();
        // Same session mutex as manage.ps1. Acquire and release on this thread.
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            match WaitForSingleObject(handle, 250) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
                _ => {
                    CloseHandle(handle);
                    Err(error("安装脚本正在运行，请稍后刷新。"))
                }
            }
        }
    }
}
impl Drop for SetupLock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Core {
    #[default]
    Absent,
    Installed {
        id: String,
        version: String,
        parked: bool,
    },
    Conflict(String),
}

pub(super) struct CoreLayout {
    pub receipt: Receipt,
    pub parked: bool,
    // Only paths whose contents were verified against the receipt.
    pub deployed: Files,
}

pub(super) fn core_key(key: &str) -> bool {
    key == SHADER
        || key.starts_with("garrysmod/addons/lilsource_core/")
        || (key.starts_with("garrysmod/shaders/fxc/lilsrc_") && key.ends_with(".vcs"))
}
pub(super) fn transaction_key(key: &str) -> bool {
    key == RECEIPT
        || key
            .strip_prefix(PARK)
            .is_some_and(|k| key_valid(k) && core_key(k))
}

impl VersionInfo {
    pub fn has_core(&self) -> bool {
        [
            SHADER,
            VERSION,
            "garrysmod/shaders/fxc/lilsrc_model_vs30.vcs",
            "garrysmod/shaders/fxc/lilsrc_surface_ps30.vcs",
        ]
        .iter()
        .all(|key| self.files.get(*key).is_some_and(Option::is_some))
    }
}

impl Engine {
    pub fn core_displaced(&self) -> bool {
        matches!(self.core, Core::Installed { parked: true, .. })
            && !self.root.join(PARK).join(SHADER).is_file()
    }

    pub fn save_installed_core(&mut self) -> Result<()> {
        let _lock = SetupLock::acquire()?;
        if self.pending() || self.checked_core()?.is_none() {
            return Err(error("请先刷新安装状态。"));
        }
        self.state.omitted_core = None;
        self.core = self.discover_lil()?;
        Ok(())
    }
    fn read_core(&self) -> Result<Option<CoreLayout>> {
        let path = safe(&self.root, RECEIPT)?;
        if !path.try_exists()? {
            if safe(&self.root, &format!("{PARK}{SHADER}"))?.try_exists()? {
                return Err(error("暂存目录中仍有核心，但安装记录缺失。请先检查文件。"));
            }
            return Ok(None);
        }
        let mut receipt: Receipt = serde_json::from_slice(&fs::read(path)?)
            .map_err(|_| error("旧版或无效的安装记录，请用管理包修复。"))?;
        normalize(&mut receipt.files, false)?;
        if receipt.version.is_empty()
            || !receipt.files.contains_key(SHADER)
            || !receipt.files.contains_key(VERSION)
            || receipt
                .files
                .iter()
                .any(|(k, h)| !core_key(k) || h.is_none())
        {
            return Err(error("安装记录需要迁移，请用管理包重新安装。"));
        }
        let mut deployed = Files::new();
        for (key, digest) in &receipt.files {
            let stored = format!("{PARK}{key}");
            for path in [key, &stored] {
                let actual = hash(&safe(&self.root, path)?)?;
                if actual == *digest {
                    deployed.insert(path.clone(), digest.clone());
                } else if actual.is_some() && path != SHADER {
                    return Err(error(format!(
                        "配套文件与安装记录不符，请先检查文件。\n{path}"
                    )));
                }
            }
            if !deployed.contains_key(key) && !deployed.contains_key(&stored) {
                // A third-party installer may have replaced only the shared DLL.
                // Never import the replacement as lilToon or mark it for removal.
                if key == SHADER
                    && self.state.profiles.iter().any(|p| {
                        p.id == LIL_ID && p.versions.iter().any(|v| v.files == receipt.files)
                    })
                    && hash(&self.blob(digest.as_ref().unwrap()))? == *digest
                {
                    continue;
                }
                return Err(error(format!(
                    "缺少原版文件，请用管理包修复并启用。\n{key}"
                )));
            }
        }
        let parked = !deployed.contains_key(SHADER);
        Ok(Some(CoreLayout {
            receipt,
            parked,
            deployed,
        }))
    }

    pub(super) fn discover_lil(&mut self) -> Result<Core> {
        let Some(CoreLayout {
            receipt,
            parked,
            deployed,
        }) = self.read_core()?
        else {
            if self.state.omitted_core.take().is_some() {
                self.save()?;
            }
            return Ok(Core::Absent);
        };
        let files = receipt.files;
        if let Some(id) = &self.state.omitted_core
            && *id == fingerprint(&files)
        {
            return Ok(Core::Installed {
                id: id.clone(),
                version: receipt.version,
                parked,
            });
        }
        self.state.omitted_core = None;
        for (key, digest) in &files {
            let stored = format!("{PARK}{key}");
            if let Some(source) = [key, &stored]
                .into_iter()
                .find(|k| deployed.contains_key(*k))
            {
                self.store(&safe(&self.root, source)?, digest.as_ref().unwrap())?;
            }
            self.state.baseline.entry(key.clone()).or_insert(None);
        }
        let index = self
            .state
            .profiles
            .iter()
            .position(|p| p.id == LIL_ID || p.name.eq_ignore_ascii_case("Gmod-lilToon"))
            .unwrap_or_else(|| {
                self.state.profiles.push(Profile {
                    id: LIL_ID.into(),
                    name: "Gmod-lilToon".into(),
                    versions: vec![],
                });
                self.state.profiles.len() - 1
            });
        let profile = &mut self.state.profiles[index];
        profile.id = LIL_ID.into();
        profile.name = "Gmod-lilToon".into();
        let version_id = if let Some(v) = profile.versions.iter().find(|v| v.files == files) {
            v.id.clone()
        } else {
            let mut label = receipt.version.clone();
            if profile.versions.iter().any(|v| v.label == label) {
                label.push_str(&format!(
                    " ({})",
                    &text_hash(&serde_json::to_string(&files)?)[..8]
                ));
            }
            let id = id();
            profile.versions.push(VersionInfo {
                id: id.clone(),
                label,
                files,
                package_dir: None,
            });
            id
        };
        if !parked {
            self.state.active_version = Some(version_id.clone());
        }
        self.save()?;
        Ok(Core::Installed {
            id: version_id,
            version: receipt.version,
            parked,
        })
    }

    pub(super) fn checked_core(&self) -> Result<Option<CoreLayout>> {
        let existing = self.read_core()?;
        if let Some(CoreLayout {
            receipt, parked, ..
        }) = &existing
        {
            let key = fingerprint(&receipt.files);
            if self.state.omitted_core.as_ref() == Some(&key)
                && matches!(&self.core,Core::Installed{parked:p,version,..} if p==parked && version==&receipt.version)
            {
                return Ok(existing);
            }
            let Some(saved) = self
                .state
                .profiles
                .iter()
                .find(|p| p.id == LIL_ID)
                .and_then(|p| p.versions.iter().find(|v| v.files == receipt.files))
            else {
                return Err(error("安装记录已变化，请刷新后重试。"));
            };
            if self.core
                != (Core::Installed {
                    id: saved.id.clone(),
                    version: receipt.version.clone(),
                    parked: *parked,
                })
            {
                return Err(error("安装状态已变化，请刷新后重试。"));
            }
        } else if self.core != Core::Absent {
            return Err(error("安装记录已变化，请刷新后重试。"));
        }
        Ok(existing)
    }
    // Include the receipt and parked files in the DLL's recovery journal.
    pub(super) fn plan_core(&self, files: &Files, after: &mut Files) -> Result<()> {
        let existing = self.checked_core()?;
        if let Some(layout) = &existing {
            // Reconcile live and parked copies in the same rollback journal.
            for path in layout.deployed.keys() {
                after.entry(path.clone()).or_insert(None);
            }
        }
        let target: Files = files
            .iter()
            .filter(|(k, h)| core_key(k) && h.is_some())
            .map(|(k, h)| (k.clone(), h.clone()))
            .collect();
        if let Some(version_hash) = target.get(VERSION).and_then(Option::as_ref) {
            let version = fs::read_to_string(self.blob(version_hash))?
                .trim()
                .to_owned();
            if version.is_empty() {
                return Err(error("核心版本文件为空"));
            }
            let data = serde_json::to_string_pretty(&Receipt {
                version,
                files: target,
            })?;
            let digest = text_hash(&data);
            atomic_write(&self.blob(&digest), data.as_bytes())?;
            after.insert(RECEIPT.into(), Some(digest));
        } else if target.len() > 1 {
            return Err(error(
                "该版本含有不完整的 lilToon 核心，请重新导入完整版本。",
            ));
        } else if let Some(layout) = existing {
            for (key, digest) in layout.receipt.files {
                after.insert(format!("{PARK}{key}"), digest);
            }
        }
        Ok(())
    }
}
