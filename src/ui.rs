use crate::{
    discovery,
    engine::{Engine, VersionInfo},
};
use eframe::egui::{self, Color32, RichText};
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
pub struct Switcher {
    engine: Option<Engine>,
    games: Vec<PathBuf>,
    selected: Option<String>,
    current: Option<String>,
    launching: bool,
    manage: bool,
    go: Arc<AtomicBool>,
    dialog: Option<AddDialog>,
    message: Option<String>,
    update_rx: Option<mpsc::Receiver<Result<String, String>>>,
    release: Option<Result<String, String>>,
    started: bool,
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
            launching,
            manage: !launching,
            go,
            dialog: None,
            message: None,
            update_rx: None,
            release: None,
            started: false,
        };
        if let Some(root) = root {
            app.open(root);
        }
        app
    }
    fn open(&mut self, root: PathBuf) {
        match Engine::open(root.clone()) {
            Ok(e) => {
                self.engine = Some(e);
                self.selected = None;
                self.refresh();
                let _ = discovery::save_root(&root);
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }
    fn refresh(&mut self) {
        if let Some(e) = &self.engine {
            match e.current() {
                Ok(id) => {
                    self.current = id.clone();
                    self.selected = id;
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
        let result = self.engine.as_mut().unwrap().switch(&v);
        match result {
            Ok(()) => {
                self.refresh();
                if self.launching && !self.manage {
                    self.go.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => self.message = Some(e.to_string()),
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
        egui::Window::new(if d.existing.is_some() {
            "添加着色器的新版本"
        } else {
            "添加着色器"
        })
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show(ctx, |ui| {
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
            submit = ui
                .add_enabled(
                    !d.name.trim().is_empty() && !d.version.trim().is_empty(),
                    egui::Button::new("保存"),
                )
                .clicked();
        });
        if !open {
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
                Ok(()) => self.refresh(),
                Err(err) => self.message = Some(err.to_string()),
            }
        }
    }
    fn show_update(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let current = self.engine.as_ref().and_then(|e| {
            e.state
                .profiles
                .iter()
                .find(|p| p.id == "gmod-liltoon")
                .and_then(|p| {
                    p.versions
                        .iter()
                        .find(|v| Some(&v.id) == self.current.as_ref())
                        .map(|v| v.label.clone())
                })
        });
        let current = current.as_deref().unwrap_or(if self.current.is_some() {
            "未启用"
        } else {
            "未识别"
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Gmod-lilToon");
            ui.label(format!("当前版本：{current}"));
            match &self.release {
                None => {
                    ui.label("最新版：获取中");
                }
                Some(Err(_)) => {
                    ui.label("最新版：获取失败");
                    if ui.small_button("重试").clicked() {
                        self.start_update(ctx);
                    }
                }
                Some(Ok(tag)) => {
                    ui.label("最新版：");
                    if ui.link(tag).clicked() {
                        if let Err(err) = discovery::open_release(tag) {
                            self.message = Some(err.to_string());
                        }
                    }
                }
            }
        });
    }
    fn list(&mut self, ui: &mut egui::Ui) {
        let items: Vec<_> = self
            .engine
            .as_ref()
            .map(|e| {
                e.state
                    .profiles
                    .iter()
                    .flat_map(|p| {
                        p.versions
                            .iter()
                            .map(move |v| (v.id.clone(), format!("{}  /  {}", p.name, v.label)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if items.is_empty() {
            ui.label("还没有保存的版本。点击「管理着色器」或「添加着色器」开始。");
            return;
        }
        egui::ScrollArea::vertical()
            .max_height((ui.available_height() - 65.0).max(80.0))
            .show(ui, |ui| {
                for (id, label) in items {
                    let label = if self.current.as_ref() == Some(&id) {
                        format!("{label}  · 正在使用")
                    } else {
                        label
                    };
                    let response = ui.selectable_label(self.selected.as_ref() == Some(&id), label);
                    if response.clicked() {
                        self.selected = Some(id);
                    }
                }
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
        egui::TopBottomPanel::bottom("coexist_notice").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("着色器理论上可以共存，需要各方提供 game_shader_dx9.dll 源码。有意合作，欢迎");
                ui.hyperlink_to(
                    "向 Gmod-lilToon 提交 Issue",
                    "https://github.com/SHOOTING-STAR-C/Gmod-lilToon/issues",
                );
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(10.0);
            ui.heading(if self.launching && !self.manage {
                "选一个着色器启动游戏"
            } else {
                "管理着色器"
            });
            ui.add_space(8.0);
            let root = self.engine.as_ref().map(|e| e.root.clone());
            ui.horizontal_wrapped(|ui| {
                ui.label("游戏位置");
                if let Some(p) = &root {
                    ui.label(RichText::new(p.display().to_string()).small());
                } else {
                    ui.label("还没找到游戏");
                }
                if ui.small_button("选择").clicked() {
                    self.choose_folder();
                }
                if ui.small_button("定位 GMod 安装目录").clicked() {
                    self.games = discovery::games();
                    if self.games.len() == 1 {
                        self.open(self.games[0].clone());
                    } else if self.games.is_empty() {
                        self.message = Some("没找到 GMod，请点击「选择」手动选择目录。".into());
                    } else {
                        self.message = Some("找到了多个 GMod 目录，请在旁边选择。".into());
                    }
                }
                if self.games.len() > 1 {
                    let games = self.games.clone();
                    egui::ComboBox::from_id_salt("games")
                        .selected_text("其他游戏目录")
                        .show_ui(ui, |ui| {
                            for p in games {
                                if ui
                                    .selectable_label(false, p.display().to_string())
                                    .clicked()
                                {
                                    self.open(p);
                                }
                            }
                        });
                }
            });
            let current_name = self.engine.as_ref().and_then(|e| {
                e.state.profiles.iter().find_map(|p| {
                    p.versions
                        .iter()
                        .find(|v| Some(&v.id) == self.current.as_ref())
                        .map(|v| format!("{} / {}", p.name, v.label))
                })
            });
            let pending = self.engine.as_ref().is_some_and(|e| e.pending());
            if pending {
                ui.colored_label(Color32::DARK_RED, "上次切换没有完成，请重新打开切换器。");
            } else {
                ui.label(
                    RichText::new(format!(
                        "当前着色器：{}",
                        current_name.as_deref().unwrap_or("未识别")
                    ))
                    .strong(),
                );
            }
            self.show_update(ui, ctx);
            ui.separator();
            ui.label(RichText::new("已保存的着色器版本").strong());
            self.list(ui);
            ui.add_space(8.0);
            if self.launching && !self.manage {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            self.selected.is_some() && !pending,
                            egui::Button::new("用这个启动"),
                        )
                        .clicked()
                    {
                        self.switch(ctx);
                    }
                    if ui
                        .add_enabled(
                            self.engine.is_some() && !pending,
                            egui::Button::new("保持当前，启动游戏"),
                        )
                        .clicked()
                    {
                        self.launch_current(ctx);
                    }
                    if ui.button("管理着色器").clicked() {
                        self.manage = true;
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            self.selected.is_some() && !pending,
                            egui::Button::new("切换到这个"),
                        )
                        .clicked()
                    {
                        self.switch(ctx);
                    }
                    ui.menu_button("添加着色器", |ui| {
                        if ui.button("从文件夹导入").clicked() {
                            self.add_dialog(true, false);
                            ui.close();
                        }
                        if ui.button("保存游戏里正在用的").clicked() {
                            self.add_dialog(false, false);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("给选中的着色器添加新版").clicked() {
                            self.add_dialog(true, true);
                            ui.close();
                        }
                    });
                    if self.launching && ui.button("返回启动").clicked() {
                        self.manage = false;
                    }
                });
            }
        });
        self.show_add(ctx);
        if self.message.is_some() {
            let mut open = true;
            egui::Window::new("提示")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(self.message.as_ref().unwrap());
                    if ui.button("知道了").clicked() {
                        self.message = None;
                    }
                });
            if !open {
                self.message = None;
            }
        }
    }
}
