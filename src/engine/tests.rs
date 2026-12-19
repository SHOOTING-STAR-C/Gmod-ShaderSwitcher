use super::*;
use crate::manager::{Action, Outcome, Package};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn put(root: &Path, key: &str, data: &[u8]) {
    let path = root.join(key);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[test]
fn package_paths_follow_versions_and_survive_relocation() -> Result<()> {
    let temp = Fixture(std::env::temp_dir().join(format!("原包测试 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, SHADER, b"live");
    put(&root, "install.cmd", b"");
    let a = temp.0.join("原包 A");
    let b = temp.0.join("原包 B");
    put(&a, SHADER, b"A");
    put(&a, "一键安装.cmd", b"");
    put(&b, "payload/bin/win64/game_shader_dx9.dll", b"B");
    put(&b, "setup.bat", b"");
    let open = || Engine::open_in(root.clone(), &local);
    let mut e = open()?;
    e.add("Test".into(), "1".into(), None, Some(&a), vec![])?;
    let key = e.state.profiles[0].id.clone();
    e.add(
        "Test".into(),
        "2".into(),
        Some(&key),
        Some(&b.join("payload")),
        vec![],
    )?;
    let mut e = open()?;
    let versions = e.state.profiles[0].versions.clone();
    assert_eq!(versions[0].saved_package().as_ref(), Some(&a));
    assert_eq!(versions[1].saved_package().as_ref(), Some(&b));
    fs::rename(a.join("一键安装.cmd"), a.join("custom-installer.py"))?;
    assert_eq!(versions[0].saved_package().as_ref(), Some(&a));
    fs::rename(a.join("custom-installer.py"), a.join("一键安装.cmd"))?;
    assert!(e.remember_package(&versions[0].id, &root).is_err());
    assert!(e.remember_package(&versions[0].id, &b).is_err());
    let moved = temp.0.join("moved");
    fs::rename(&a, &moved)?;
    assert!(versions[0].saved_package().is_none());
    e.remember_package(&versions[0].id, &moved)?;
    let e = open()?;
    assert_eq!(
        e.state.profiles[0].versions[0].saved_package(),
        Some(moved.clone())
    );
    put(&moved, SHADER, b"B");
    assert!(e.state.profiles[0].versions[0].saved_package().is_none());
    assert_eq!(fs::read(root.join(SHADER))?, b"live");
    Ok(())
}

#[test]
fn legacy_package_needs_a_unique_matching_payload_and_script() -> Result<()> {
    let temp = Fixture(std::env::temp_dir().join(format!("旧版测试 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, SHADER, b"A");
    let extra = "garrysmod/shaders/fxc/file.vcs";
    put(&root, extra, b"program");
    let mut e = Engine::open_in(root.clone(), &local)?;
    e.add("Test".into(), "1".into(), None, None, vec![extra.into()])?;
    assert!(!fs::read_to_string(e.dir.join("state.json"))?.contains("PackageDir"));
    let e = Engine::open_in(root.clone(), &local)?;
    let v = &e.state.profiles[0].versions[0];
    let dir = root.join("garrysmod/自定义目录/模型包/着色器");
    put(&dir, SHADER, b"A");
    put(&dir, extra, b"program");
    assert!(v.find_package(&root).is_none());
    put(&dir, "一键安装.cmd", b"");
    assert_eq!(v.find_package(&root), Some(dir.clone()));
    put(&dir, extra, b"other");
    assert!(v.find_package(&root).is_none());
    put(&dir, extra, b"program");
    let other = dir.with_file_name("copy");
    put(&other, SHADER, b"A");
    put(&other, extra, b"program");
    put(&other, "install.ps1", b"");
    assert!(v.find_package(&root).is_none());
    put(&other, SHADER, b"another version");
    assert_eq!(v.find_package(&root), Some(dir));
    let nested = root.join("任意位置/任意版本");
    put(&nested, "setup.cmd", b"");
    put(&nested.join("payload"), SHADER, b"B");
    let mut b = v.clone();
    b.files = Files::from([(SHADER.to_owned(), Some(text_hash("B")))]);
    assert_eq!(b.find_package(&root), Some(nested));
    Ok(())
}

#[test]
fn metadata_is_not_an_import_path() {
    for path in [
        "artifacts/gmod-liltoon/installed.json",
        "artifacts/gmod-liltoon/disabled/bin/win64/game_shader_dx9.dll",
    ] {
        assert!(!key_valid(path));
        assert!(transaction_key(path));
    }
    for path in [
        "artifacts/gmod-liltoon/disabled/../secret",
        "artifacts/gmod-liltoon/disabled/garrysmod/addons/user/data.txt",
        "artifacts/gmod-liltoon/disabled/bin/win64/foreign.dll",
    ] {
        assert!(!transaction_key(path));
    }
}

#[test]
fn delete_library_profile_preserves_game_sources_and_shared_files() -> Result<()> {
    let temp = Fixture(std::env::temp_dir().join(format!("着色器删除测试 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, SHADER, b"live");
    let first = temp.0.join("first");
    let second = temp.0.join("second");
    let shared = "garrysmod/materials/a.vtf";
    for folder in [&first, &second] {
        put(folder, shared, b"shared");
    }
    put(&first, SHADER, b"live");
    put(&second, SHADER, b"other");
    let mut e = Engine::open_in(root.clone(), &local)?;
    e.add("A".into(), "1".into(), None, Some(&first), vec![])?;
    let key = e.state.profiles[0].id.clone();
    e.add("A".into(), "2".into(), Some(&key), Some(&first), vec![])?;
    e.add("B".into(), "1".into(), None, Some(&second), vec![])?;
    e.state.active_version = Some(e.state.profiles[0].versions[0].id.clone());
    put(&root, shared, b"shared");
    let deployed = e.deployed_files(&key, None)?;
    assert!(deployed.contains_key(SHADER));
    assert!(!deployed.contains_key(shared));
    e.state.before = Some(Files::new());
    assert!(e.remove_versions(&key, None, None).is_err());
    e.state.before = None;
    assert_eq!(e.remove_versions(&key, None, None)?, 2);
    assert!(!e.blob(&text_hash("live")).exists());
    assert!(e.blob(&text_hash("shared")).is_file());
    assert_eq!(fs::read(root.join(shared))?, b"shared");
    assert_eq!(fs::read(root.join(SHADER))?, b"live");
    assert_eq!(fs::read(first.join(SHADER))?, b"live");
    let e = Engine::open_in(root, &local)?;
    assert!(e.state.active_version.is_none());
    assert_eq!(e.state.profiles.len(), 1);
    assert_eq!(e.state.profiles[0].name, "B");
    Ok(())
}

#[test]
fn version_only_deletion_survives_reopen() -> Result<()> {
    let temp = Fixture(std::env::temp_dir().join(format!("版本删除 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, SHADER, b"live");
    let source = temp.0.join("import");
    put(&source, SHADER, b"live");
    let mut e = Engine::open_in(root.clone(), &local)?;
    e.add("Shader".into(), "1".into(), None, Some(&source), vec![])?;
    let key = e.state.profiles[0].id.clone();
    let first = e.state.profiles[0].versions[0].id.clone();
    put(&source, SHADER, b"another");
    e.add(
        "Shader".into(),
        "2".into(),
        Some(&key),
        Some(&source),
        vec![],
    )?;
    let second = e.state.profiles[0].versions[1].id.clone();
    assert!(e.deployed_files(&key, Some(&second))?.is_empty());
    assert!(e.deployed_files(&key, Some(&first))?.contains_key(SHADER));
    assert_eq!(e.remove_versions(&key, Some(&second), None)?, 1);
    let mut e = Engine::open_in(root.clone(), &local)?;
    assert_eq!(e.state.profiles[0].versions.len(), 1);
    assert_eq!(e.current()?, Some(first.clone()));
    assert_eq!(e.remove_versions(&key, Some(&first), None)?, 1);
    assert!(e.state.profiles.is_empty());
    assert_eq!(fs::read(root.join(SHADER))?, b"live");
    assert_eq!(fs::read(source.join(SHADER))?, b"another");
    Ok(())
}

#[test]
#[ignore = "GMod must be closed"]
fn deployed_deletion_rechecks_hashes_and_rolls_back_on_lock() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = Fixture(std::env::temp_dir().join(format!("删除回退 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    let source = temp.0.join("import");
    let resource = "garrysmod/addons/fixture/example.vtf";
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, "garrysmod/addons/fixture/user.txt", b"user");
    put(&root, SHADER, b"live");
    put(&root, resource, b"resource");
    put(&source, SHADER, b"live");
    put(&source, resource, b"resource");
    let mut e = Engine::open_in(root.clone(), &local)?;
    e.add("Shader".into(), "1".into(), None, Some(&source), vec![])?;
    let key = e.state.profiles[0].id.clone();
    let first = e.state.profiles[0].versions[0].id.clone();
    let plan = e.deployed_files(&key, None)?;
    assert_eq!(plan.len(), 2);
    put(&root, SHADER, b"external");
    assert!(e.remove_versions(&key, None, Some(&plan)).is_err());
    assert_eq!(fs::read(root.join(SHADER))?, b"external");
    put(&root, SHADER, b"live");
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(root.join(SHADER))?;
    assert!(e.remove_versions(&key, None, Some(&plan)).is_err());
    drop(lock);
    assert_eq!(fs::read(root.join(resource))?, b"resource");
    let mut e = Engine::open_in(root.clone(), &local)?;
    assert_eq!(e.remove_versions(&key, Some(&first), Some(&plan))?, 1);
    assert!(!root.join(resource).exists() && !root.join(SHADER).exists());
    assert_eq!(fs::read(source.join(SHADER))?, b"live");
    assert_eq!(fs::read(source.join(resource))?, b"resource");
    assert_eq!(
        fs::read(root.join("garrysmod/addons/fixture/user.txt"))?,
        b"user"
    );
    assert!(Engine::open_in(root, &local)?.state.profiles.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires a trusted extracted setup in LILTOON_TEST_PACKAGE and GMod closed"]
fn real_manager_round_trip() -> Result<()> {
    let package = Package::open(Path::new(
        &std::env::var_os("LILTOON_TEST_PACKAGE").unwrap(),
    ))?;
    let temp = Fixture(std::env::temp_dir().join(format!("着色器测试 {}", id())));
    let root = temp.0.join("game");
    let local = temp.0.join("local");
    put(&root, "garrysmod/gameinfo.txt", b"test");
    put(&root, "bin/win64/gmod.exe", b"test");
    let run = |a| match package.run(&root, a, None)? {
        Outcome::Done(log) => Ok(log),
        Outcome::Confirm(log, _) => Err(error(log)),
    };
    let open = || Engine::open_in(root.clone(), &local);
    run(Action::Install)?;
    let mut engine = open()?;
    let core = engine.state.profiles[0].versions[0].clone();
    let package_dir = package.script.parent().unwrap();
    engine.remember_package(&core.id, package_dir)?;
    let reopened = open()?;
    assert_eq!(
        reopened.state.profiles[0].versions[0]
            .saved_package()
            .as_deref(),
        Some(package_dir)
    );
    assert!(
        engine
            .remove_versions(LIL_ID, Some("missing"), None)
            .is_err()
    );
    let mut history = core.clone();
    history.id = id();
    history.label = "旧版".into();
    let old_id = history.id.clone();
    engine.state.profiles[0].versions.push(history);
    assert_eq!(engine.remove_versions(LIL_ID, Some(&old_id), None)?, 1);
    assert_eq!(engine.state.profiles[0].versions.len(), 1);
    assert_eq!(engine.current()?.as_ref(), Some(&core.id));
    let other = temp.0.join("another shader");
    put(&other, SHADER, b"other");
    put(&other, "garrysmod/shaders/fxc/other.vcs", b"program");
    engine.add("Test".into(), "1".into(), None, Some(&other), vec![])?;
    let second = engine.state.profiles[1].versions[0].clone();
    let mut incomplete = core.clone();
    incomplete.files.retain(|k, _| k == SHADER);
    assert!(engine.switch(&incomplete).is_err());
    assert_eq!(engine.current()?.as_ref(), Some(&core.id));
    engine.switch(&second)?;
    assert_eq!(fs::read(root.join(SHADER))?, b"other");
    assert!(run(Action::Status)?.contains("已关闭"));
    let mut engine = open()?;
    assert_eq!(engine.current()?.as_ref(), Some(&second.id));
    assert!(matches!(engine.core, Core::Installed { parked: true, .. }));
    engine.switch(&core)?;
    assert!(run(Action::Status)?.contains("已启用"));
    assert!(!root.join("garrysmod/shaders/fxc/other.vcs").exists());
    // A stand-alone installer takes over only the shared DLL. A refresh must
    // keep its identity separate from the still present lilToon resources.
    put(&root, SHADER, b"other");
    put(&root, "garrysmod/shaders/fxc/other.vcs", b"program");
    let mut engine = open()?;
    assert!(engine.core_displaced());
    assert_eq!(engine.current()?.as_ref(), Some(&second.id));
    assert!(engine.deployed_files(LIL_ID, Some(&core.id)).is_err());
    engine.switch(&core)?;
    assert!(run(Action::Status)?.contains("已启用"));
    assert_eq!(hash(&root.join(SHADER))?, core.files[SHADER]);
    run(Action::Disable)?;
    for key in core.files.keys().filter(|k| k.as_str() != SHADER) {
        fs::copy(root.join(lil::PARK).join(key), root.join(key))?;
    }
    let mut engine = open()?;
    assert!(matches!(engine.core, Core::Installed { parked: true, .. }));
    let plan = engine.deployed_files(LIL_ID, None)?;
    assert_eq!(plan.len(), 2 * core.files.len());
    assert!(!plan.contains_key(SHADER));
    engine.switch(&core)?;
    assert!(run(Action::Status)?.contains("已启用"));
    for key in core.files.keys() {
        assert!(!root.join(lil::PARK).join(key).exists());
    }
    run(Action::Disable)?;
    let mut engine = open()?;
    assert!(engine.current()?.is_none());
    engine.switch(&core)?;
    run(Action::Uninstall)?;
    let mut engine = open()?;
    assert_eq!(engine.core, Core::Absent);
    engine.switch(&second)?;
    assert!(
        !root
            .join("garrysmod/shaders/fxc/lilsrc_model_vs30.vcs")
            .exists()
    );
    engine.switch(&core)?;
    assert!(run(Action::Status)?.contains("已启用"));
    put(&root, SHADER, b"modified");
    assert!(engine.switch(&second).is_err());
    let Outcome::Confirm(log, token) = package.run(&root, Action::Install, None)? else {
        panic!("missing confirmation")
    };
    assert!(log.contains("将覆盖"));
    assert_eq!(fs::read(root.join(SHADER))?, b"modified");
    assert!(matches!(
        package.run(&root, Action::Install, Some(&token))?,
        Outcome::Done(_)
    ));
    let mut engine = open()?;
    engine.switch(&second)?;
    run(Action::Uninstall)?;
    assert_eq!(fs::read(root.join(SHADER))?, b"other");
    assert_eq!(open()?.core, Core::Absent);
    engine = open()?;
    engine.switch(&core)?;
    engine.remove_versions(LIL_ID, None, None)?;
    engine = open()?;
    assert!(matches!(engine.core, Core::Installed { parked: false, .. }));
    assert!(!engine.state.profiles.iter().any(|p| p.id == LIL_ID));
    engine.save_installed_core()?;
    assert!(engine.state.profiles.iter().any(|p| p.id == LIL_ID));
    engine.switch(&second)?;
    let plan = engine.deployed_files(LIL_ID, None)?;
    assert!(!plan.contains_key(SHADER));
    assert!(plan.contains_key(lil::RECEIPT));
    assert!(plan.contains_key(&format!("{}{SHADER}", lil::PARK)));
    engine.remove_versions(LIL_ID, None, Some(&plan))?;
    assert_eq!(fs::read(root.join(SHADER))?, b"other");
    assert_eq!(open()?.core, Core::Absent);
    engine.switch(&core)?;
    let plan = engine.deployed_files(LIL_ID, None)?;
    assert_eq!(plan.len(), 26);
    engine.remove_versions(LIL_ID, None, Some(&plan))?;
    assert!(!root.join(SHADER).exists());
    assert_eq!(open()?.core, Core::Absent);
    Ok(())
}
