use crate::{
    discovery,
    engine::{Engine, Files, VersionInfo},
};
use eframe::egui::{self, Align2, Color32, FontId, Frame, RichText, Stroke, vec2};
const BACK: Color32 = Color32::from_rgb(22, 25, 37);
const PANEL: Color32 = Color32::from_rgb(30, 34, 49);
const RAISED: Color32 = Color32::from_rgb(45, 50, 70);
const ACCENT: Color32 = Color32::from_rgb(185, 179, 255);
const TEXT: Color32 = Color32::from_rgb(241, 243, 255);
const DIM: Color32 = Color32::from_rgb(165, 175, 201);
const GREEN: Color32 = Color32::from_rgb(117, 227, 195);
const WARN: Color32 = Color32::from_rgb(255, 169, 149);
const GROUP_NUMBER: &str = "2164084625";
const ISSUE_URL: &str = "https://github.com/SHOOTING-STAR-C/Gmod-lilToon/issues/new";

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BACK;
    v.window_fill = PANEL;
    v.extreme_bg_color = BACK;
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = Color32::from_rgb(78, 74, 132);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, RAISED);
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(64, 70, 99);
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, ACCENT);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(13., 7.);
        s.spacing.window_margin = 20.into();
        s.interaction.selectable_labels = false;
        for kind in [egui::TextStyle::Body, egui::TextStyle::Button] {
            s.text_styles.insert(kind, FontId::proportional(14.));
        }
    });
}
fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(BACK).strong())
        .fill(ACCENT)
        .corner_radius(7)
}

fn heading(ui: &mut egui::Ui, title: &str, status: &str, color: Color32) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 115.).max(80.);
        ui.allocate_ui(vec2(w, 46.), |ui| {
            ui.add(egui::Label::new(RichText::new(title).size(30.).strong()).truncate())
                .on_hover_text(title);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            Frame::new()
                .fill(color.gamma_multiply(0.12))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .corner_radius(7)
                .show(ui, |ui| {
                    ui.colored_label(color, status);
                });
        });
    });
}

struct Request {
    action: Action,
    overwrite: Option<(String, String)>,
}
struct Job {
    action: Action,
    rx: mpsc::Receiver<Result<Outcome, String>>,
}
struct PackageLookup {
    id: String,
    name: String,
    rx: mpsc::Receiver<Option<PathBuf>>,
}
use crate::{
    engine::{Core, LIL_ID},
    manager::{Action, Outcome, Package, Report},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

struct AddDialog {
    existing: Option<String>,
    name: String,
    version: String,
    import: bool,
    extras: Vec<String>,
}
struct DeleteDialog {
    id: String,
    version_id: Option<String>,
    name: String,
    versions: Vec<String>,
    files: Result<Files, String>,
    remove_files: bool,
}

fn delete_button() -> egui::Button<'static> {
    egui::Button::new(RichText::new("删除").color(WARN)).frame(false)
}

fn log_details(ui: &mut egui::Ui, log: &str) {
    egui::CollapsingHeader::new("查看原始日志")
        .id_salt(log)
        .show(ui, |ui| {
            ui.add(egui::Label::new(log).wrap().selectable(true));
        });
}

pub struct Switcher {
    engine: Option<Engine>,
    games: Vec<PathBuf>,
    selected: Option<String>,
    current: Option<String>,
    live_dll: Option<String>,
    focused: bool,
    launching: bool,
    manage: bool,
    go: Arc<AtomicBool>,
    dialog: Option<AddDialog>,
    delete: Option<DeleteDialog>,
    report: Option<Report>,
    message: Option<String>,
    update_rx: Option<mpsc::Receiver<Result<String, String>>>,
    release: Option<Result<String, String>>,
    started: bool,
    package: Option<Package>,
    request: Option<Request>,
    job: Option<Job>,
    lookup: Option<PackageLookup>,
    notice: String,
}
impl Switcher {
    pub fn new(
        root: Option<PathBuf>,
        games: Vec<PathBuf>,
        launching: bool,
        go: Arc<AtomicBool>,
    ) -> Self {
        let mut app = Self {
            engine: None,
            games,
            selected: None,
            current: None,
            live_dll: None,
            focused: false,
            launching,
            manage: !launching,
            go,
            dialog: None,
            delete: None,
            report: None,
            message: None,
            update_rx: None,
            release: None,
            started: false,
            package: Package::bundled(),
            request: None,
            job: None,
            lookup: None,
            notice: String::new(),
        };
        if let Some(root) = root {
            app.open(root);
        }
        app
    }
    fn open(&mut self, root: PathBuf) {
        self.lookup = None;
        self.notice.clear();
        match Engine::open(root.clone()) {
            Ok(e) => {
                self.engine = Some(e);
                self.selected = None;
                self.refresh();
                let _ = discovery::save_root(&root);
            }
            Err(e) => {
                self.engine = None;
                self.current = None;
                self.selected = None;
                self.message = Some(e.to_string());
            }
        }
    }
    fn refresh(&mut self) {
        if let Some(e) = &self.engine {
            self.live_dll = e.live_shader_hash().ok().flatten();
            match e.current() {
                Ok(id) => {
                    self.current = id.clone();
                    self.selected = id.or_else(|| match &e.core {
                        Core::Installed { id, .. } => Some(id.clone()),
                        _ => None,
                    });
                }
                Err(err) => {
                    self.current = None;
                    self.message = Some(err.to_string());
                }
            }
        }
    }
    fn start_update(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.update_rx = Some(rx);
        self.release = None;
        std::thread::spawn(move || {
            let result = discovery::latest_release().map_err(|e| e.to_string());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn update_status(&mut self) {
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                self.release = Some(result);
                self.update_rx = None;
            }
        }
    }
    fn selected_version(&self) -> Option<VersionInfo> {
        let id = self.selected.as_ref()?;
        self.engine
            .as_ref()?
            .state
            .profiles
            .iter()
            .flat_map(|p| &p.versions)
            .find(|v| &v.id == id)
            .cloned()
    }
    fn selected_profile(&self) -> Option<(String, String)> {
        let id = self.selected.as_ref()?;
        self.engine
            .as_ref()?
            .state
            .profiles
            .iter()
            .find(|p| p.versions.iter().any(|v| &v.id == id))
            .map(|p| (p.id.clone(), p.name.clone()))
    }
    fn add_dialog(&mut self, import: bool, existing: bool) {
        if self.engine.is_none() {
            self.message = Some("请先选择游戏目录。".into());
            return;
        }
        let profile = if existing {
            match self.selected_profile() {
                Some(p) => Some(p),
                None => {
                    self.message = Some("请先在列表里选一个着色器。".into());
                    return;
                }
            }
        } else {
            None
        };
        self.dialog = Some(AddDialog {
            name: profile.as_ref().map(|p| p.1.clone()).unwrap_or_default(),
            existing: profile.map(|p| p.0),
            version: String::new(),
            import,
            extras: Vec::new(),
        });
    }
    fn switch(&mut self, ctx: &egui::Context) {
        let Some(v) = self.selected_version() else {
            self.message = Some("请先选一个着色器版本。".into());
            return;
        };
        if self.current.as_ref() == Some(&v.id) && self.launching && !self.manage {
            self.launch_current(ctx);
            return;
        }
        let result = self.engine.as_mut().unwrap().switch(&v);
        match result {
            Ok(()) => {
                self.refresh();
                self.notice = format!("已切换到 {}，请重新启动游戏。", v.label);
                if self.launching && !self.manage {
                    self.go.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => {
                self.message = Some(format!(
                    "{e}\n\n若切换未生效，请先退出游戏，再点「打开原包目录」手动运行安装脚本。"
                ))
            }
        }
    }
    fn launch_current(&mut self, ctx: &egui::Context) {
        if self.engine.as_ref().is_some_and(|e| !e.pending()) {
            self.go.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.message = Some("请先选择游戏目录。若上次切换未完成，请重新打开切换器。".into());
        }
    }
    fn choose_folder(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("选择 GMod 游戏文件夹")
            .pick_folder()
        {
            self.open(p);
        }
    }
    fn show_add(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let mut open = true;
        let mut submit = false;
        let response = egui::Modal::new("add".into()).show(ctx, |ui| {
            ui.set_width(390.);
            ui.heading(if d.existing.is_some() {
                "添加着色器的新版本"
            } else {
                "添加着色器"
            });
            ui.label("着色器名称");
            ui.add_enabled(
                d.existing.is_none(),
                egui::TextEdit::singleline(&mut d.name),
            );
            ui.label("版本名称");
            ui.text_edit_singleline(&mut d.version);
            if !d.import {
                ui.separator();
                ui.label("如果还有贴图、额外 DLL 或专用文件夹，可以一起保存。");
                ui.horizontal(|ui| {
                    if ui.button("选文件").clicked() {
                        if let Some(e) = &self.engine {
                            if let Some(paths) =
                                rfd::FileDialog::new().set_directory(&e.root).pick_files()
                            {
                                match e.resource_keys(paths) {
                                    Ok(keys) => d.extras.extend(keys),
                                    Err(err) => self.message = Some(err.to_string()),
                                }
                            }
                        }
                    }
                    if ui.button("选文件夹").clicked() {
                        if let Some(e) = &self.engine {
                            if let Some(path) =
                                rfd::FileDialog::new().set_directory(&e.root).pick_folder()
                            {
                                match e.resource_keys(vec![path]) {
                                    Ok(keys) => d.extras.extend(keys),
                                    Err(err) => self.message = Some(err.to_string()),
                                }
                            }
                        }
                    }
                });
                if !d.extras.is_empty() {
                    ui.label(format!("已选 {} 个文件", d.extras.len()));
                }
            } else {
                ui.label("下一步选择解压后的着色器文件夹。");
            }
            ui.separator();
            ui.horizontal(|ui| {
                submit = ui
                    .add_enabled(
                        !d.name.trim().is_empty() && !d.version.trim().is_empty(),
                        primary(if d.import {
                            "选择文件夹"
                        } else {
                            "保存"
                        }),
                    )
                    .clicked();
                if ui.button("取消").clicked() {
                    open = false;
                }
            });
        });
        if !open || response.should_close() {
            return;
        }
        if !submit {
            self.dialog = Some(d);
            return;
        }
        let package = if d.import {
            match rfd::FileDialog::new()
                .set_title("选择只包含该着色器的解压文件夹")
                .pick_folder()
            {
                Some(path) => Some(path),
                None => {
                    self.dialog = Some(d);
                    return;
                }
            }
        } else {
            None
        };
        if let Some(e) = &mut self.engine {
            match e.add(
                d.name.trim().into(),
                d.version.trim().into(),
                d.existing.as_deref(),
                package.as_deref(),
                d.extras,
            ) {
                Ok(()) => {
                    let added = e
                        .state
                        .profiles
                        .iter()
                        .find(|p| p.name.eq_ignore_ascii_case(d.name.trim()))
                        .and_then(|p| p.versions.last())
                        .map(|v| v.id.clone());
                    self.refresh();
                    self.selected = added;
                    self.notice = "已保存到版本库。".into();
                }
                Err(err) => self.message = Some(err.to_string()),
            }
        }
    }
    fn show_original(
        &mut self,
        name: &str,
        dir: &std::path::Path,
        remember: Option<&str>,
    ) -> crate::engine::Result<()> {
        discovery::open_folder(dir)?;
        self.notice = format!("已打开 {name} 原包。请退出游戏后手动运行安装脚本。");
        if let (Some(id), Some(engine)) = (remember, &mut self.engine)
            && let Err(err) = engine.remember_package(id, dir)
        {
            self.notice = format!("已打开原包，但未能保存位置。{err}");
        }
        Ok(())
    }

    fn bind_original(&mut self, title: &str, version: &VersionInfo) -> crate::engine::Result<()> {
        self.lookup = None;
        let name = format!("{title} {}", version.label);
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(format!("请选择 {name} 的原包文件夹（含安装脚本）"))
            .pick_folder()
        {
            version.check_package(&dir)?;
            self.show_original(&name, &dir, Some(&version.id))?;
        }
        Ok(())
    }

    fn open_original(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        version: Option<&VersionInfo>,
        lil: bool,
    ) -> crate::engine::Result<()> {
        let name = version.map_or_else(|| title.to_owned(), |v| format!("{title} {}", v.label));
        if let Some(dir) = version.and_then(VersionInfo::saved_package) {
            return self.show_original(&name, &dir, None);
        }
        if lil
            && let Some(pkg) = &self.package
            && let Some(dir) = pkg.script.parent()
            && version
                .is_none_or(|v| v.matches_release(&pkg.version) && v.check_package(dir).is_ok())
        {
            discovery::open_folder(dir)?;
            self.notice = "已打开当前 lilToon 管理包。请退出游戏后运行「01-一键安装.cmd」。".into();
            return Ok(());
        }
        if let (Some(engine), Some(v)) = (&self.engine, version) {
            let game = engine.root.clone();
            let version = v.clone();
            let ctx = ctx.clone();
            let (tx, rx) = mpsc::channel();
            self.lookup = Some(PackageLookup {
                id: v.id.clone(),
                name,
                rx,
            });
            std::thread::spawn(move || {
                let _ = tx.send(version.find_package(&game));
                ctx.request_repaint();
            });
        }
        Ok(())
    }

    fn poll_package(&mut self) {
        let Some(lookup) = &self.lookup else { return };
        let dir = match lookup.rx.try_recv() {
            Ok(dir) => dir,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => None,
        };
        let PackageLookup { id, name, .. } = self.lookup.take().unwrap();
        if self.selected.as_ref() != Some(&id) || self.selected_version().is_none() {
            return;
        }
        if let Some(dir) = dir {
            if let Err(err) = self.show_original(&name, &dir, Some(&id)) {
                self.message = Some(err.to_string());
            }
        } else {
            self.message = Some(format!(
                "无法确定 {name} 的原包位置。\n请右键点击「打开原包目录」，指定含安装脚本的文件夹。"
            ));
        }
    }
    fn select_package(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("选择解压后的 Gmod-lilToon 管理包")
            .pick_folder()
        {
            match Package::open(&dir) {
                Ok(p) => {
                    self.package = Some(p);
                    self.notice = "已载入管理包。".into();
                }
                Err(e) => self.message = Some(e.to_string()),
            }
        }
    }
    fn request(&mut self, action: Action) {
        if self.package.is_none() {
            self.select_package();
        }
        if self.package.is_some() && self.engine.is_some() {
            self.request = Some(Request {
                action,
                overwrite: None,
            });
        }
    }
    fn run_manager(&mut self, ctx: &egui::Context, request: Request) {
        let (Some(pkg), Some(engine)) = (self.package.clone(), self.engine.as_ref()) else {
            return;
        };
        let root = engine.root.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let action = request.action;
        self.job = Some(Job { action, rx });
        self.notice.clear();
        std::thread::spawn(move || {
            let token = request.overwrite.as_ref().map(|(_, s)| s.as_str());
            let result = pkg.run(&root, action, token).map_err(|e| e.to_string());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn poll_manager(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("管理脚本意外中断，请检查文件。".into()),
        };
        let action = job.action;
        self.job = None;
        match result {
            Ok(Outcome::Confirm(details, token)) => {
                self.request = Some(Request {
                    action,
                    overwrite: Some((details, token)),
                });
            }
            other => {
                if let Some(e) = &self.engine {
                    self.open(e.root.clone());
                }
                self.report = Some(match other {
                    Ok(Outcome::Done(log)) => {
                        if action == Action::Install
                            && let (Some(engine), Some(pkg)) = (&mut self.engine, &self.package)
                            && let Core::Installed { id, version, .. } = engine.core.clone()
                            && version == pkg.version
                            && let Some(dir) = pkg.script.parent()
                            && engine
                                .state
                                .profiles
                                .iter()
                                .any(|p| p.versions.iter().any(|v| v.id == id))
                            && let Err(err) = engine.remember_package(&id, dir)
                        {
                            self.message = Some(format!("安装已完成，但没能记住原包位置。{err}"));
                        }
                        if action == Action::Update {
                            self.start_update(ctx);
                        }
                        Report::done(action, log, self.engine.as_ref().map(|e| &e.core))
                    }
                    Err(log) => Report::failed(action, log),
                    _ => unreachable!(),
                });
            }
        }
    }
    fn request_delete(&mut self, id: &str, version_id: Option<&str>) {
        let Some(e) = &self.engine else { return };
        let Some(p) = e.state.profiles.iter().find(|p| p.id == id) else {
            return;
        };
        let targets: Vec<_> = p
            .versions
            .iter()
            .filter(|v| version_id.is_none_or(|key| key == v.id))
            .collect();
        if targets.is_empty() {
            return;
        }
        self.delete = Some(DeleteDialog {
            id: p.id.clone(),
            version_id: version_id.map(str::to_owned),
            name: p.name.clone(),
            versions: targets.iter().map(|v| v.label.clone()).collect(),
            files: e.deployed_files(id, version_id).map_err(|e| e.to_string()),
            remove_files: false,
        });
    }
    fn confirm_delete(&mut self, ctx: &egui::Context, mut d: DeleteDialog) {
        let mut cancel = false;
        let response = egui::Modal::new("delete".into()).show(ctx, |ui| {
            ui.set_width(480.);
            ui.heading(if d.version_id.is_some() {
                "删除这个版本？"
            } else {
                "删除整组着色器？"
            });
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.57)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&d.name).size(19.).color(ACCENT)).wrap());
                    ui.add(
                        egui::Label::new(format!("将从库中移除  {}", d.versions.join("、"))).wrap(),
                    );
                    ui.colored_label(DIM, "原始导入文件夹始终保留。");
                    ui.separator();
                    let available = d.files.as_ref().is_ok_and(|f| !f.is_empty());
                    ui.add_enabled(
                        available,
                        egui::Checkbox::new(&mut d.remove_files, "同时删除游戏目录里已部署的文件"),
                    );
                    match &d.files {
                        Err(err) => {
                            ui.colored_label(WARN, err);
                        }
                        Ok(files) if files.is_empty() => {
                            ui.colored_label(
                                DIM,
                                "没有找到可确认属于所选版本的部署文件，只移除库记录。",
                            );
                        }
                        Ok(files) => {
                            if d.remove_files {
                                ui.colored_label(
                                    WARN,
                                    format!(
                                        "将从游戏中删除以下 {} 个文件。请先退出游戏和本机服务端。",
                                        files.len()
                                    ),
                                );
                            } else {
                                ui.label("只从库中移除，保留游戏中的文件和当前使用状态。");
                            }
                            if let Some(e) = &self.engine {
                                ui.add(
                                    egui::Label::new(e.root.display().to_string())
                                        .wrap()
                                        .selectable(true),
                                );
                            }
                            egui::CollapsingHeader::new(format!("查看文件清单（{}）", files.len()))
                                .id_salt((&d.id, &d.version_id))
                                .show(ui, |ui| {
                                    for key in files.keys() {
                                        ui.add(egui::Label::new(key).wrap().selectable(true));
                                    }
                                });
                        }
                    }
                });
            ui.add_space(5.);
            ui.horizontal(|ui| {
                cancel = ui.button("取消").clicked();
                ui.add(
                    primary(if d.remove_files {
                        "删除记录和游戏文件"
                    } else {
                        "仅从库中移除"
                    })
                    .fill(WARN),
                )
                .clicked()
            })
            .inner
        });
        if response.inner {
            if let Some(engine) = &mut self.engine {
                let deployed = d.files.as_ref().ok().filter(|_| d.remove_files);
                match engine.remove_versions(&d.id, d.version_id.as_deref(), deployed) {
                    Ok(count) => {
                        let remaining = engine
                            .state
                            .profiles
                            .iter()
                            .find(|p| p.id == d.id)
                            .and_then(|p| p.versions.last())
                            .map(|v| v.id.clone());
                        let previous = self.selected.clone().filter(|key| {
                            engine
                                .state
                                .profiles
                                .iter()
                                .any(|p| p.versions.iter().any(|v| &v.id == key))
                        });
                        self.refresh();
                        self.selected = previous.or(remaining).or(self.selected.take());
                        self.notice = match deployed {
                            Some(files) => format!(
                                "已移除 {count} 个版本，删除了 {} 个游戏文件。",
                                files.len()
                            ),
                            None => format!("已移除 {count} 个版本，游戏文件未改动。"),
                        };
                    }
                    Err(e) => self.message = Some(e.to_string()),
                }
            }
        } else if !cancel && !response.should_close() {
            self.delete = Some(d);
        }
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.job {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            egui::Modal::new("busy".into()).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("正在{}，请稍候…", job.action.label()));
                });
            });
        } else if let Some(d) = self.delete.take() {
            self.confirm_delete(ctx, d);
        } else if let Some(r) = &self.report {
            let resp = egui::Modal::new("result".into()).show(ctx, |ui| {
                ui.set_width(470.);
                ui.label(RichText::new(&r.title).size(20.).color(if r.warning {
                    WARN
                } else {
                    GREEN
                }));
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.55)
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(&r.body).wrap().selectable(true));
                        ui.add_space(5.);
                        log_details(ui, &r.log);
                    });
                ui.add(primary("知道了")).clicked()
            });
            if resp.inner || resp.should_close() {
                self.report = None;
            }
        } else if let Some(msg) = &self.message {
            let resp = egui::Modal::new("message".into()).show(ctx, |ui| {
                ui.set_width(480.);
                ui.heading("操作详情");
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.55)
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(msg).wrap().selectable(true));
                    });
                ui.add(primary("关闭")).clicked()
            });
            if resp.inner || resp.should_close() {
                self.message = None;
            }
        } else if let Some(req) = self.request.take() {
            let mut cancel = false;
            let resp = egui::Modal::new("request".into()).show(ctx, |ui| {
                ui.set_width(470.);
                let overwrite = req.overwrite.is_some();
                ui.heading(if overwrite {
                    "文件已被修改"
                } else {
                    req.action.label()
                });
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.55)
                    .show(ui, |ui| {
                        if let Some((log, _)) = &req.overwrite {
                            let warning = if log.contains("原 DLL 会自动备份") {
                                "当前 DLL 来自其他着色器或已被修改。确认后会先备份它，再启用 lilToon。其他列出的改动请自行备份。"
                            } else {
                                req.action.overwrite_warning()
                            };
                            ui.colored_label(WARN, warning);
                            for file in crate::manager::affected_files(log) {
                                ui.add(egui::Label::new(file).wrap().selectable(true));
                            }
                            log_details(ui, log);
                        } else {
                            ui.label(req.action.description());
                            if let Some(p) = &self.package {
                                ui.colored_label(
                                    DIM,
                                    format!("请确认管理包来源可信。\n{}", p.script.display()),
                                );
                                if req.action == Action::Install {
                                    ui.label(format!("安装版本    {}", p.version));
                                }
                            }
                            if let Some(e) = &self.engine {
                                ui.label(format!("游戏目录    {}", e.root.display()));
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    cancel = ui.button("取消").clicked();
                    let danger = overwrite || req.action == Action::Uninstall;
                    let caption = if overwrite {
                        if req.action == Action::Uninstall {
                            "确认删除"
                        } else {
                            "确认覆盖"
                        }
                    } else {
                        req.action.label()
                    };
                    ui.add(primary(caption).fill(if danger { WARN } else { ACCENT }))
                        .clicked()
                })
                .inner
            });
            if resp.inner {
                self.run_manager(ctx, req);
            } else if !cancel && !resp.should_close() {
                self.request = Some(req);
            }
        } else {
            self.show_add(ctx);
        }
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("game")
            .exact_height(76.)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.label(RichText::new("着色器管理器").size(19.).strong());
                        ui.label(RichText::new("Garry's Mod").size(13.).color(DIM));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("刷新")
                            .on_hover_text("重新核对游戏目录和文件")
                            .clicked()
                        {
                            if let Some(e) = &self.engine {
                                self.open(e.root.clone());
                            } else {
                                self.games = discovery::games();
                                if self.games.len() == 1 {
                                    self.open(self.games[0].clone());
                                }
                            }
                            self.start_update(ctx);
                        }
                        ui.menu_button(
                            if self.engine.is_some() {
                                "更换目录"
                            } else {
                                "选择游戏目录"
                            },
                            |ui| {
                                if ui.button("手动选择…").clicked() {
                                    ui.close();
                                    self.choose_folder();
                                }
                                if ui.button("重新扫描 Steam 库").clicked() {
                                    self.games = discovery::games();
                                    match self.games.len() {
                                        0 => {
                                            self.message =
                                                Some("未找到 GMod，请手动选择游戏目录。".into())
                                        }
                                        1 => {
                                            self.open(self.games[0].clone());
                                            ui.close();
                                        }
                                        _ => (),
                                    }
                                }
                                for root in self.games.clone() {
                                    if ui.button(root.display().to_string()).clicked() {
                                        ui.close();
                                        self.open(root);
                                    }
                                }
                            },
                        );
                        let path = self
                            .engine
                            .as_ref()
                            .map(|e| e.root.display().to_string())
                            .unwrap_or("尚未选择游戏".into());
                        if let Some(engine) = &self.engine
                            && ui.button("打开游戏目录").on_hover_text(&path).clicked()
                            && let Err(err) = discovery::open_folder(&engine.root)
                        {
                            self.message = Some(err.to_string());
                        }
                        ui.add(
                            egui::Label::new(RichText::new(&path).color(DIM).size(13.)).truncate(),
                        )
                        .on_hover_text(path);
                    });
                });
            });
    }
    fn profiles(&self) -> Vec<(String, String, Vec<VersionInfo>)> {
        let mut items = vec![(LIL_ID.to_owned(), "Gmod-lilToon".to_owned(), vec![])];
        if let Some(e) = &self.engine {
            for p in &e.state.profiles {
                if p.id == LIL_ID {
                    items[0].2 = p.versions.clone();
                } else {
                    items.push((p.id.clone(), p.name.clone(), p.versions.clone()));
                }
            }
        }
        items
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        let profiles = self.profiles();
        let selected = self
            .selected_profile()
            .map(|p| p.0)
            .unwrap_or(LIL_ID.into());
        let width = (ctx.content_rect().width() * 0.28).clamp(246., 280.);
        egui::SidePanel::left("library")
            .resizable(false)
            .exact_width(width)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(5.);
                    ui.label(RichText::new("着色器库").color(DIM).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.manage {
                            ui.menu_button("＋ 添加", |ui| {
                                if ui.button("从文件夹导入").clicked() {
                                    ui.close();
                                    self.add_dialog(true, false);
                                }
                                if ui.button("保存当前着色器").clicked() {
                                    ui.close();
                                    self.add_dialog(false, false);
                                }
                            });
                        } else if ui.button("管理").clicked() {
                            self.manage = true;
                        }
                    });
                });
                ui.add_space(4.);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (id, name, versions) in &profiles {
                        let active = versions
                            .iter()
                            .find(|v| Some(&v.id) == self.current.as_ref());
                        let show_delete = self.manage && !versions.is_empty();
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 68.),
                            egui::Sense::hover(),
                        );
                        let mut select_rect = rect;
                        if show_delete {
                            select_rect.max.x -= 80.;
                        }
                        let resp = ui.interact(
                            select_rect,
                            ui.id().with(("profile", id)),
                            egui::Sense::click(),
                        );
                        let p = ui.painter_at(rect);
                        if &selected == id || resp.hovered() || resp.has_focus() {
                            p.rect_filled(
                                rect,
                                9.,
                                if &selected == id {
                                    Color32::from_rgb(57, 57, 93)
                                } else {
                                    RAISED
                                },
                            );
                        }
                        if resp.has_focus() {
                            p.rect_stroke(
                                rect,
                                9.,
                                Stroke::new(1_f32, ACCENT),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if &selected == id {
                            p.rect_filled(
                                egui::Rect::from_center_size(
                                    rect.left_center() + vec2(2., 0.),
                                    vec2(4., 34.),
                                ),
                                2.,
                                ACCENT,
                            );
                        }
                        let start = rect.left_center() + vec2(20., 0.);
                        let p = ui.painter_at(select_rect);
                        p.text(
                            start - vec2(0., 11.),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::proportional(16.),
                            TEXT,
                        );
                        let (status, color) = match active {
                            Some(v) => (format!("使用中   {}", v.label), GREEN),
                            None if id == LIL_ID
                                && let Some(Core::Installed {
                                    parked, version, ..
                                }) = self.engine.as_ref().map(|e| &e.core) =>
                            {
                                if *parked {
                                    (format!("已停用   {version}"), DIM)
                                } else {
                                    (format!("使用中   {version}"), GREEN)
                                }
                            }
                            None if versions.is_empty() => ("未安装".to_string(), DIM),
                            None => (format!("{} 个已保存版本", versions.len()), DIM),
                        };
                        p.text(
                            start + vec2(0., 13.),
                            Align2::LEFT_CENTER,
                            status,
                            FontId::proportional(13.),
                            color,
                        );
                        if resp
                            .on_hover_text(name)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.selected =
                                active.or_else(|| versions.last()).map(|v| v.id.clone());
                            self.notice.clear();
                        }
                        if show_delete {
                            let can_delete = self.engine.as_ref().is_some_and(|e| !e.pending());
                            let area = egui::Rect::from_center_size(
                                rect.right_center() - vec2(41., 0.),
                                vec2(78., 34.),
                            );
                            let mut buttons = ui.new_child(
                                egui::UiBuilder::new()
                                    .id_salt(("remove_profile", id))
                                    .max_rect(area)
                                    .layout(egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    )),
                            );
                            let button =
                                egui::Button::new(RichText::new("删除整组").size(13.).color(WARN))
                                    .frame(false);
                            let clicked = buttons
                                .add_enabled(can_delete, button)
                                .on_disabled_hover_text("请先刷新，恢复上次未完成的切换。")
                                .on_hover_text(format!("删除着色器「{name}」的所有已保存版本"))
                                .clicked();
                            if clicked {
                                self.request_delete(id, None);
                            }
                        }
                    }
                });
            });
    }
    fn core_controls(&mut self, ui: &mut egui::Ui, core: &Core) {
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            if let Some(pkg) = &self.package {
                ui.colored_label(DIM, "本地包");
                ui.label(&pkg.version);
                if ui
                    .link("更换")
                    .on_hover_text(pkg.script.display().to_string())
                    .clicked()
                {
                    self.select_package();
                }
            } else if ui.button("选择管理包").clicked() {
                self.select_package();
            }
            ui.add_space(16.);
            ui.colored_label(DIM, "稳定版");
            match &self.release {
                None => {
                    ui.colored_label(DIM, "查询中…");
                }
                Some(Err(e)) => {
                    if ui.link("重试").on_hover_text(e).clicked() {
                        self.start_update(ui.ctx());
                    }
                }
                Some(Ok(tag)) => {
                    if ui.link(tag).clicked()
                        && let Err(e) = discovery::open_release(tag)
                    {
                        self.message = Some(e.to_string());
                    }
                }
            }
        });
        if let Core::Conflict(reason) = core {
            ui.colored_label(WARN, reason);
        }
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            let other_active = self
                .engine
                .as_ref()
                .is_some_and(|e| e.root.join(crate::engine::SHADER).is_file())
                && !matches!(core, Core::Installed { parked: false, .. });
            let action = match core {
                Core::Installed { parked: false, .. } => Action::Disable,
                Core::Installed { parked: true, .. } => Action::Enable,
                _ => Action::Install,
            };
            let occupied = matches!(core, Core::Installed { parked: true, .. }) && other_active;
            let label = if action == Action::Install && self.package.is_none() {
                "选择管理包安装"
            } else if matches!(core, Core::Conflict(_)) {
                "修复并启用"
            } else if occupied {
                "切换并启用"
            } else {
                action.label()
            };
            if ui.add(primary(label)).clicked() {
                self.request(action);
            }
            if matches!(core, Core::Installed { .. }) && ui.button("检查更新").clicked() {
                self.request(Action::Update);
            }
            if ui.button("检查文件").clicked() {
                self.request(Action::Status);
            }
            if !matches!(core, Core::Absent) {
                ui.menu_button("更多", |ui| {
                    if action != Action::Install && ui.button("安装本地包").clicked() {
                        ui.close();
                        self.request(Action::Install);
                    }
                    if ui.button(RichText::new("卸载核心").color(WARN)).clicked() {
                        ui.close();
                        self.request(Action::Uninstall);
                    }
                });
            }
        });
        if matches!(core, Core::Absent) && self.package.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(
                    "下载管理包",
                    "https://github.com/SHOOTING-STAR-C/Gmod-lilToon/releases/latest",
                );
                ui.colored_label(DIM, "完整解压 setup.zip 后选择所在文件夹。");
            });
        }
    }
    fn details(&mut self, ui: &mut egui::Ui) {
        let Some(engine) = &self.engine else {
            heading(ui, "连接游戏", "尚未连接", WARN);
            ui.colored_label(DIM, "选择包含 bin 和 garrysmod 的目录");
            ui.add_space(8.);
            if ui.add(primary("选择 GarrysMod 文件夹")).clicked() {
                self.choose_folder();
            }
            return;
        };
        let core = engine.core.clone();
        let pending = engine.pending();
        let chosen = self
            .selected_profile()
            .map(|p| p.0)
            .unwrap_or(LIL_ID.into());
        let items = self.profiles();
        let (id, title, versions) = items.iter().find(|p| p.0 == chosen).unwrap_or(&items[0]);
        let lil = id == LIL_ID;
        let active = versions
            .iter()
            .find(|v| Some(&v.id) == self.current.as_ref());
        let displaced = lil && engine.core_displaced();
        let (status, subtitle, color) = if let Some(v) = active {
            (
                "正在使用",
                format!(
                    "{}     /     {} 个文件",
                    v.label,
                    v.files.values().flatten().count()
                ),
                GREEN,
            )
        } else if lil {
            match &core {
                Core::Installed {
                    version,
                    parked: false,
                    ..
                } => ("正在使用", format!("{version}    已保留游戏文件"), GREEN),
                Core::Installed {
                    version,
                    parked: true,
                    ..
                } => (
                    "已停用",
                    if displaced {
                        format!("{version}    主 DLL 已更换，可从版本库恢复")
                    } else {
                        format!("{version}    已暂存")
                    },
                    ACCENT,
                ),
                Core::Conflict(_) => ("需要检查", "安装记录与文件不一致".into(), WARN),
                _ => ("未安装", "安装公共核心，启用模型着色".into(), ACCENT),
            }
        } else {
            (
                "未启用",
                format!("已保存 {} 个版本", versions.len()),
                ACCENT,
            )
        };
        let target = versions
            .iter()
            .find(|v| Some(&v.id) == self.selected.as_ref())
            .or(active)
            .or_else(|| versions.last());
        heading(ui, title, status, color);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 155.).max(90.);
            ui.allocate_ui_with_layout(
                vec2(w, 32.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&subtitle).size(15.).color(DIM)).truncate(),
                    )
                    .on_hover_text(&subtitle);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if target.is_some() || (lil && self.package.is_some()) {
                    let label = target.map_or("", |v| v.label.as_str());
                    let mut tip = format!(
                        "{title} {label}\n切换未生效？退出游戏后，手动运行原包里的安装脚本。"
                    );
                    if target.is_some() {
                        tip.push_str("\n右键可重新指定原包位置。");
                    }
                    let searching = self
                        .lookup
                        .as_ref()
                        .is_some_and(|lookup| target.is_some_and(|v| v.id == lookup.id));
                    let button = ui
                        .button(if searching {
                            "正在查找…"
                        } else {
                            "打开原包目录"
                        })
                        .on_hover_text(tip);
                    let result = if button.secondary_clicked()
                        && let Some(v) = target
                    {
                        self.bind_original(title, v)
                    } else if button.clicked() && !searching {
                        self.lookup = None;
                        self.selected = target.map(|v| v.id.clone());
                        self.open_original(ui.ctx(), title, target, lil)
                    } else {
                        Ok(())
                    };
                    if let Err(err) = result {
                        self.message = Some(err.to_string());
                    }
                }
            });
        });
        ui.add_space(4.);
        if pending {
            ui.colored_label(WARN, "上次切换没有完成，请刷新以恢复。");
            return;
        }
        if lil && self.manage {
            self.core_controls(ui, &core);
            if matches!(&core,Core::Installed{id,..} if !versions.iter().any(|v|v.id==*id)) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(DIM, "已安装的版本未保存在库中。");
                    if ui.link("重新保存到库").clicked()
                        && let Some(engine) = &mut self.engine
                    {
                        match engine.save_installed_core() {
                            Ok(()) => self.refresh(),
                            Err(err) => self.message = Some(err.to_string()),
                        }
                    }
                });
            }
        }
        ui.add_space(12.);
        ui.separator();
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("已保存的版本").size(16.).strong());
            if self.manage && !versions.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.link("＋ 导入新版").clicked() {
                        self.selected = target.map(|v| v.id.clone());
                        self.add_dialog(true, true);
                    }
                });
            }
        });
        if versions.is_empty() {
            ui.colored_label(
                DIM,
                if lil && matches!(core, Core::Installed { .. }) {
                    "当前没有保存的版本。"
                } else if self.manage {
                    "安装后，已校验的版本会自动保存在这里。"
                } else {
                    "还没有保存的版本。可进入管理界面安装，或直接启动游戏。"
                },
            );
        }
        for v in versions.iter().rev() {
            let active = Some(&v.id) == self.current.as_ref();
            let parked = matches!(&core,Core::Installed{id,parked:true,..} if id==&v.id);
            let incomplete = lil && !v.has_core();
            let selected = target.is_some_and(|t| t.id == v.id);
            Frame::new()
                .fill(if selected { RAISED } else { PANEL })
                .inner_margin(egui::Margin::symmetric(15, 9))
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let right = ui.available_width() - if self.manage { 176. } else { 125. };
                        let row = ui.allocate_ui_with_layout(
                            vec2(right, 32.),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(13., 14.), egui::Sense::hover());
                                ui.painter().circle_stroke(
                                    r.center(),
                                    5.,
                                    Stroke::new(1.5_f32, if active { GREEN } else { DIM }),
                                );
                                if active {
                                    ui.painter().circle_filled(r.center(), 2.5, GREEN);
                                }
                                ui.add(
                                    egui::Label::new(RichText::new(&v.label).size(15.)).truncate(),
                                )
                                .on_hover_text(&v.label);
                                if incomplete {
                                    ui.colored_label(WARN, "缺少核心文件");
                                }
                            },
                        );
                        if row
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "选中 {} 后可打开它的原包目录，不会切换着色器。",
                                v.label
                            ))
                            .clicked()
                        {
                            self.selected = Some(v.id.clone());
                            self.notice.clear();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.manage {
                                if ui
                                    .add(delete_button())
                                    .on_hover_text(format!("仅删除版本 {}", v.label))
                                    .clicked()
                                {
                                    self.request_delete(id, Some(&v.id));
                                }
                                ui.add_space(6.);
                            }
                            if active && self.manage {
                                ui.colored_label(GREEN, "使用中");
                            } else {
                                let label = if !self.manage {
                                    "用这个启动"
                                } else if parked {
                                    "切换并启用"
                                } else {
                                    "切换"
                                };
                                let button = if !self.manage || parked {
                                    primary(label)
                                } else {
                                    egui::Button::new(label)
                                };
                                if ui
                                    .add_enabled(
                                        !incomplete && !matches!(core, Core::Conflict(_)),
                                        button,
                                    )
                                    .on_disabled_hover_text(if incomplete {
                                        "旧记录只含部分文件，请通过管理包安装完整版本。"
                                    } else {
                                        "请先检查 lilToon 安装记录。"
                                    })
                                    .clicked()
                                {
                                    self.selected = Some(v.id.clone());
                                    self.switch(ui.ctx());
                                }
                            }
                        });
                    });
                });
        }
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .min_height(if self.launching { 128. } else { 114. })
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(22, 11)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let current = self.engine.as_ref().and_then(|e| {
                        e.state.profiles.iter().find_map(|p| {
                            p.versions
                                .iter()
                                .find(|v| Some(&v.id) == self.current.as_ref())
                                .map(|v| format!("{}   {}", p.name, v.label))
                        })
                    });
                    if self.launching {
                        if self.manage {
                            if ui.button("返回启动").clicked() {
                                self.manage = false;
                            }
                        } else if ui.button("保持当前，启动游戏").clicked() {
                            self.launch_current(ctx);
                        }
                    }
                    if !self.notice.is_empty() {
                        ui.add(
                            egui::Label::new(RichText::new(&self.notice).color(GREEN)).truncate(),
                        )
                        .on_hover_text(&self.notice);
                    } else if let Some(s) = current {
                        ui.colored_label(DIM, "当前");
                        ui.add(egui::Label::new(RichText::new(&s).color(GREEN)).truncate())
                            .on_hover_text(s);
                    } else {
                        ui.colored_label(DIM, "更改着色器前，请退出游戏和本机服务端。");
                    }
                });
                ui.separator();
                ui.spacing_mut().item_spacing = vec2(5., 4.);
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(DIM, "遇到问题？欢迎加入 QQ 交流群");
                    if ui
                        .link(GROUP_NUMBER)
                        .on_hover_text("点击复制群号")
                        .clicked()
                    {
                        ui.ctx().copy_text(GROUP_NUMBER.to_owned());
                        self.notice = format!("已复制 QQ 群号 {GROUP_NUMBER}。");
                    }
                    ui.colored_label(DIM, "或在 GitHub 上");
                    ui.hyperlink_to("提交 Issue", ISSUE_URL)
                        .on_hover_text("在 Gmod-lilToon 仓库新建 Issue");
                });
                ui.colored_label(
                    DIM,
                    "可保存多个着色器，按需切换。着色器理论可共存，需要整合game_shader_dx9.dll源码。",
                );
            });
    }
}
impl eframe::App for Switcher {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.started {
            self.started = true;
            self.start_update(ctx);
        }
        self.update_status();
        self.poll_manager(ctx);
        self.poll_package();
        // A standalone installer can replace the shared DLL while this window
        // is open. Re-read the receipt before displaying the next action.
        let focused = ctx.input(|i| i.focused);
        if focused
            && !self.focused
            && self.job.is_none()
            && self.request.is_none()
            && self.delete.is_none()
            && self.dialog.is_none()
            && let Some(engine) = &self.engine
            && !engine.pending()
            && let Ok(hash) = engine.live_shader_hash()
            && hash != self.live_dll
        {
            self.open(engine.root.clone());
            self.notice = "检测到游戏中的着色器已更换，已刷新安装状态。".into();
        }
        self.focused = focused;
        self.header(ctx);
        self.footer(ctx);
        self.sidebar(ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BACK).inner_margin(22))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.details(ui));
            });
        self.dialogs(ctx);
    }
}
