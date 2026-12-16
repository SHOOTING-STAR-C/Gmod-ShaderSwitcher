#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod discovery;
mod engine;
mod ui;

use eframe::egui;
use fs2::FileExt;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    if let Some(windows) = std::env::var_os("WINDIR") {
        for font in ["msyh.ttc", "simhei.ttf", "simsun.ttc"] {
            if let Ok(bytes) = fs::read(PathBuf::from(&windows).join("Fonts").join(font)) {
                defs.font_data.insert(
                    "windows-chinese".into(),
                    Arc::new(egui::FontData::from_owned(bytes)),
                );
                defs.families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "windows-chinese".into());
                break;
            }
        }
    }
    ctx.set_fonts(defs);
    ctx.set_visuals(egui::Visuals::light());
}
fn run() -> engine::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let launch = args.first().is_some_and(|v| v == "--launch");
    if launch && args.len() < 2 {
        return Err(engine::error("启动参数缺少游戏程序路径"));
    }
    let dir = engine::app_dir()?;
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("instance.lock"))?;
    lock.try_lock_exclusive()
        .map_err(|_| engine::error("切换器已在运行"))?;
    let mut games = discovery::games();
    let root = if launch {
        discovery::find_root(&PathBuf::from(&args[1]))
            .or_else(|| discovery::find_root(&std::env::current_dir().ok()?))
    } else {
        discovery::saved_root().or_else(|| discovery::find_root(&std::env::current_dir().ok()?))
    }
    .or_else(|| {
        if games.len() == 1 {
            Some(games[0].clone())
        } else {
            None
        }
    });
    if let Some(p) = &root {
        if !games.contains(p) {
            games.push(p.clone());
        }
    }
    let go = Arc::new(AtomicBool::new(false));
    let ui_go = go.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([740.0, 500.0])
            .with_min_inner_size([540.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "GMod 着色器切换器",
        options,
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            Ok(Box::new(ui::Switcher::new(root, games, launch, ui_go)))
        }),
    )
    .map_err(|e| engine::error(format!("窗口启动失败：{e}")))?;
    drop(lock);
    if launch && go.load(Ordering::SeqCst) {
        let status = std::process::Command::new(&args[1])
            .args(&args[2..])
            .status()?;
        if !status.success() {
            return Err(engine::error(format!(
                "游戏已退出，返回码 {:?}",
                status.code()
            )));
        }
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("GMod 着色器切换器")
            .set_description(e.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
