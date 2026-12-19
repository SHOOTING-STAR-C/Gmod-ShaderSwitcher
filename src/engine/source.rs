use super::*;

fn has_installer(dir: &Path) -> bool {
    dir.is_absolute()
        && !game_root(dir)
        && fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let Some((stem, ext)) = name.rsplit_once('.') else {
                    return false;
                };
                (matches!(ext, "cmd" | "bat" | "ps1" | "vbs" | "msi")
                    || (ext == "exe"
                        && (stem.contains("install")
                            || stem.contains("setup")
                            || stem.contains("安装"))))
                    && entry.file_type().is_ok_and(|t| t.is_file())
            })
        })
}

impl VersionInfo {
    pub fn matches_release(&self, release: &str) -> bool {
        self.label
            .split_once(" (")
            .map_or(self.label.as_str(), |(label, _)| label)
            == release
    }

    pub fn check_package(&self, dir: &Path) -> Result<()> {
        if !has_installer(dir) {
            return Err(error("请选择解压后含安装脚本的原包文件夹。"));
        }
        let version = dir.join("Gmod-lilToon-version.txt");
        if version.is_file() && !self.matches_release(fs::read_to_string(version)?.trim()) {
            return Err(error("这个 lilToon 安装包的版本不匹配，请重新选择。"));
        }
        for root in [dir.to_owned(), dir.join("payload")] {
            if root.join(SHADER).is_file()
                && self.files.get(SHADER) != Some(&hash(&safe(&root, SHADER)?)?)
            {
                return Err(error(
                    "这个文件夹里的着色器 DLL 与所选版本不符，请核对原包。",
                ));
            }
        }
        Ok(())
    }

    fn matches_payload(&self, dir: &Path) -> bool {
        let files = if dir.join(SHADER).is_file() {
            dir.to_owned()
        } else {
            dir.join("payload")
        };
        files.join(SHADER).is_file()
            && self.check_package(dir).is_ok()
            && self.files.iter().all(|(key, expected)| {
                key == SHADER
                    || expected.is_none()
                    || safe(&files, key)
                        .and_then(|path| hash(&path))
                        .is_ok_and(|h| &h == expected)
            })
    }

    pub fn saved_package(&self) -> Option<PathBuf> {
        let dir = self.package_dir.as_ref()?;
        if self.check_package(dir).is_ok() {
            return Some(dir.clone());
        }
        if dir.ends_with("payload")
            && dir.join(SHADER).is_file()
            && let Some(parent) = dir.parent()
            && self.check_package(parent).is_ok()
        {
            return Some(parent.to_owned());
        }
        // An explicitly imported package can use a custom installer format.
        if dir.is_absolute()
            && !game_root(dir)
            && !has_installer(dir)
            && let Some(Some(expected)) = self.files.get(SHADER)
            && hash(&safe(dir, SHADER).ok()?).ok()?.as_ref() == Some(expected)
        {
            return Some(dir.clone());
        }
        None
    }

    // Old snapshots lack the import path. Search only within the selected game,
    // including packages nested inside model bundles. Never follow junctions.
    pub fn find_package(&self, game: &Path) -> Option<PathBuf> {
        let mut queue = vec![(game.to_owned(), 0)];
        let mut found = None;
        while let Some((dir, depth)) = queue.pop() {
            if depth > 0 && self.matches_payload(&dir) {
                if found.is_some() {
                    return None;
                }
                found = Some(dir);
                continue;
            }
            if depth >= 4 {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if entry
                    .metadata()
                    .is_ok_and(|meta| meta.is_dir() && meta.file_attributes() & 0x400 == 0)
                {
                    queue.push((entry.path(), depth + 1));
                }
            }
        }
        found
    }
}

impl Engine {
    pub fn remember_package(&mut self, id: &str, dir: &Path) -> Result<()> {
        let (p, v) = self
            .state
            .profiles
            .iter()
            .enumerate()
            .find_map(|(p, profile)| {
                profile
                    .versions
                    .iter()
                    .position(|version| version.id == id)
                    .map(|v| (p, v))
            })
            .ok_or_else(|| error("找不到这个版本。"))?;
        let version = &mut self.state.profiles[p].versions[v];
        version.check_package(dir)?;
        if version.package_dir.as_deref() == Some(dir) {
            return Ok(());
        }
        let old = version.package_dir.replace(dir.to_owned());
        if let Err(err) = self.save() {
            self.state.profiles[p].versions[v].package_dir = old;
            return Err(err);
        }
        Ok(())
    }
}
