use crate::engine::{Result, error};
mod report;
pub use report::{Report, affected_files};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Install,
    Enable,
    Disable,
    Update,
    Status,
    Uninstall,
}

impl Action {
    pub fn name(self) -> &'static str {
        match self {
            Self::Install => "Install",
            Self::Enable => "Enable",
            Self::Disable => "Disable",
            Self::Update => "Update",
            Self::Status => "Status",
            Self::Uninstall => "Uninstall",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Install => "安装并启用",
            Self::Enable => "启用",
            Self::Disable => "停用",
            Self::Update => "检查更新",
            Self::Status => "检查文件",
            Self::Uninstall => "卸载",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Install => "安装这个管理包里的 lilToon。下次启动游戏时就会生效。",
            Self::Enable => "重新启用上次停用的 lilToon，无需重新下载。",
            Self::Disable => "暂时关闭 lilToon。模型和材质都会保留，之后可以随时重新启用。",
            Self::Update => "如果有新版本，将自动下载并安装。已停用的 lilToon 会保持停用。",
            Self::Status => {
                "检查 lilToon 是否安装完整，并查看最近的游戏崩溃记录。不会修改游戏文件。"
            }
            Self::Uninstall => {
                "从游戏里移除 lilToon，保留模型和版本库中的副本。之后可以从库中重新启用。"
            }
        }
    }
    pub fn overwrite_warning(self) -> &'static str {
        match self {
            Self::Uninstall => {
                "这些文件有改动。继续卸载会永久删除它们。想保留改动，请先取消并自行备份。"
            }
            _ => {
                "这些文件与原版不同，可能包含你的修改或其他着色器。继续会覆盖它们。想保留原文件，请先取消并备份。"
            }
        }
    }
}

#[derive(Clone)]
pub struct Package {
    pub script: PathBuf,
    pub version: String,
}

pub enum Outcome {
    Done(String),
    Confirm(String, String),
}
impl Package {
    pub fn open(dir: &Path) -> Result<Self> {
        let script = dir.join("manage.ps1");
        if !script.is_file() {
            return Err(error("请选择完整解压的管理包目录，里面应有 manage.ps1。"));
        }
        if !fs::read_to_string(&script)?.contains("[switch]$Gui") {
            return Err(error("管理脚本版本过旧，请选择支持图形界面的新版管理包。"));
        }
        let dist = if dir.join("Gmod-lilToon-core.zip").is_file() {
            dir.to_owned()
        } else if dir.ends_with("manager") {
            dir.parent().unwrap_or(dir).join("build/dist")
        } else {
            dir.to_owned()
        };
        if !dist.join("Gmod-lilToon-core.zip").is_file()
            || !dist.join("Gmod-lilToon-core.sha256.json").is_file()
        {
            return Err(error("缺少核心 ZIP 或校验清单，请完整解压管理包。"));
        }
        let version = fs::read_to_string(dist.join("Gmod-lilToon-version.txt"))?
            .trim()
            .to_owned();
        Ok(Self { script, version })
    }
    pub fn bundled() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        Self::open(exe.parent()?).ok()
    }
    pub fn run(&self, root: &Path, action: Action, token: Option<&str>) -> Result<Outcome> {
        let powershell = PathBuf::from(
            std::env::var_os("SystemRoot").ok_or_else(|| error("找不到 Windows 目录"))?,
        )
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut cmd = Command::new(powershell);
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "RemoteSigned",
            "-File",
        ])
        .arg(&self.script)
        .args(["-Action", action.name(), "-Game"])
        .arg(root)
        .arg("-Gui")
        .creation_flags(0x08000000);
        if let Some(token) = token {
            cmd.arg("-ConfirmHash").arg(token);
        }
        let output = cmd.output()?;
        let mut log = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !output.stderr.is_empty() {
            log.push('\n');
            log.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        if output.status.success() {
            return Ok(Outcome::Done(log));
        }
        if output.status.code() == Some(2)
            && let Some((details, token)) = log.rsplit_once("CONFIRM_SHA256=")
            && token.len() == 64
            && token.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Ok(Outcome::Confirm(
                details.trim().to_owned(),
                token.to_owned(),
            ));
        }
        Err(error(if log.is_empty() {
            format!("管理脚本退出，{}", output.status)
        } else {
            log
        }))
    }
}
