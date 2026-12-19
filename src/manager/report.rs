use super::Action;
use crate::engine::Core;

pub struct Report {
    pub title: String,
    pub body: String,
    pub warning: bool,
    pub log: String,
}

// Only paths in the changed-files section belong in an overwrite prompt.
// Keep full paths and diagnostic output in the expandable log.
pub fn affected_files(log: &str) -> Vec<String> {
    let mut files = Vec::new();
    for line in log
        .lines()
        .skip_while(|line| !line.contains("以下文件已修改"))
        .skip(1)
    {
        let path = std::path::Path::new(line.trim());
        if !path.is_absolute() {
            break;
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let kind = match file.as_ref() {
            "game_shader_dx9.dll" => "着色器主文件",
            "lilsource_status.lua" => "游戏内状态提示",
            "lilsrc_model_vs30.vcs" | "lilsrc_surface_ps30.vcs" => "模型渲染文件",
            _ => "配套文件",
        };
        files.push(format!("{kind}    {file}"));
    }
    files
}

impl Report {
    pub fn done(action: Action, log: String, core: Option<&Core>) -> Self {
        let status = log.lines().find_map(|l| l.strip_prefix("当前状态"));
        let checked = status
            .and_then(|s| s.split_once("已核对"))
            .and_then(|(_, n)| n.split_whitespace().next()?.parse::<usize>().ok());
        let mut warning = false;
        let (title, mut body) = match core {
            None => {
                warning = true;
                (
                    "还没能确认结果".into(),
                    "请重新选择游戏目录并刷新，确认当前版本后再启动游戏。".into(),
                )
            }
            Some(Core::Conflict(_)) if log.contains("主 DLL 已被替换或移除") => {
                warning = true;
                ("lilToon 当前未生效".into(), "主 DLL 已更换或缺失。点击「修复并启用」恢复 lilToon。替换其他着色器的 DLL 前会先询问并备份。".into())
            }
            Some(Core::Conflict(_)) => {
                warning = true;
                ("安装文件需要检查".into(),"有文件缺失、被修改，或与安装记录不符。请先备份想保留的改动，再用可信的管理包重新安装。".into())
            }
            Some(Core::Absent) if action == Action::Uninstall => (
                "已从游戏中移除 lilToon".into(),
                "模型和版本库中的副本都已保留。".into(),
            ),
            Some(Core::Absent)
                if action == Action::Status && status.is_some_and(|s| s.contains("未安装")) =>
            {
                (
                    "尚未安装 lilToon".into(),
                    if log.contains("未登记的着色器") {
                        "游戏中已有其他着色器文件。若想保留，请先在「＋ 添加」中保存当前着色器。"
                    } else {
                        "想使用 lilToon，请退出游戏后点击「安装并启用」。"
                    }
                    .into(),
                )
            }
            Some(Core::Absent) => {
                warning = true;
                (
                    "未找到有效的安装记录".into(),
                    "请核对游戏目录。如果以前手动装过 lilToon，请先备份，再使用管理包重新安装。"
                        .into(),
                )
            }
            Some(Core::Installed {
                version, parked, ..
            }) => {
                let state = if *parked { "已停用" } else { "已启用" };
                let title = if action == Action::Status {
                    format!("lilToon {version} {state}")
                } else if log.contains("已是最新版本") {
                    format!("已是最新版本 {version}")
                } else if action == Action::Update {
                    format!("已更新到 {version}")
                } else if action == Action::Install {
                    format!("已安装 lilToon {version}")
                } else {
                    format!("lilToon {version} {state}")
                };
                let mut body = String::new();
                if action == Action::Status
                    && let Some(n) = checked
                {
                    body.push_str(&format!("已核对 {n} 个核心文件。\n"));
                }
                if log.contains("主 DLL 已被替换或移除") && action == Action::Status {
                    body.push_str(
                        "主 DLL 已更换或缺失。点已保存版本旁的「切换并启用」可恢复 lilToon。",
                    );
                } else if *parked {
                    if log.contains("其他着色器正在使用") {
                        body.push_str("当前使用的是其他着色器。想用 lilToon，请点击对应版本旁的「切换并启用」。");
                    } else {
                        body.push_str("文件已保留。想再次使用时，点击「启用」即可。");
                    }
                } else if action == Action::Status {
                    body.push_str(
                        "要确认游戏是否已加载着色器，请进入地图，在控制台输入 lil_status。",
                    );
                } else {
                    body.push_str("下次启动游戏时会使用这个版本，无需再次启用。");
                }
                (title, body)
            }
        };
        if let Some(path) = log
            .lines()
            .find_map(|line| line.strip_prefix("原 DLL 已备份到"))
        {
            body.push_str(&format!("\n原 DLL 已备份到\n{}", path.trim()));
        }
        if log.contains("以下文件已修改") && action == Action::Status {
            warning = true;
            body.push_str("\n部分文件有改动，请在原始日志中核对路径。");
        }
        if log.contains("以下旧版本遗留文件") && action == Action::Status {
            warning = true;
            body.push_str("\n发现旧版遗留文件。更新前请备份需要保留的改动。");
        }
        let crashes = log.lines().filter(|l| l.starts_with("游戏转储  ")).count();
        if crashes > 0 {
            body.push_str(&format!(
                "\n找到 {crashes} 条游戏崩溃记录。原因尚未确定，详情见原始日志。"
            ));
        }
        Self {
            title,
            body,
            warning,
            log,
        }
    }

    pub fn failed(action: Action, log: String) -> Self {
        let reason = log
            .lines()
            .rev()
            .find_map(|s| s.strip_prefix("操作停止"))
            .unwrap_or(&log)
            .trim();
        let has = |patterns: &[&str]| patterns.iter().any(|p| reason.contains(p));
        let hint = if has(&["回退不完整"]) {
            "部分文件没有恢复。请先不要启动游戏，也不要删除临时文件。展开原始日志，查看需要恢复的目录。"
        } else if has(&["已撤销本次切换"]) {
            "本次改动已撤销，之前的文件已恢复。请关闭占用文件的程序，再试一次。"
        } else if has(&["完全退出 GMod", "退出游戏", "本机服务端"]) {
            "请先保存游戏进度，退出 GMod 并关闭本机服务端，然后重试。"
        } else if has(&["另一个管理脚本"]) {
            "有另一个安装任务正在运行。等它完成后，点击「刷新」再试。"
        } else if has(&["另一个着色器正在使用"]) {
            "当前正在使用其他着色器。请在 lilToon 的版本列表中点击「切换并启用」。"
        } else if has(&["尚未安装"]) {
            "请先选择本地管理包，点击「安装并启用」。"
        } else if has(&["64 位 GMod", "游戏根目录", "目录联接"]) {
            "请点击「更换目录」，选择包含 bin 和 garrysmod 的 GarrysMod 文件夹。"
        } else if has(&[
            "不完整或冲突",
            "位置冲突",
            "重复组件",
            "未登记文件",
            "切换前文件已变化",
        ]) {
            "安装文件的位置或内容发生了变化。请先刷新，检查文件并备份自己的改动后再重试。"
        } else if has(&[
            "SHA-256",
            "清单",
            "安装包",
            "发布包",
            "更新包",
            "附件",
            "管理包",
            "校验失败",
        ]) {
            "安装包缺少文件或没有通过校验。请从可信来源重新下载完整管理包，解压后再试。"
        } else if has(&[
            "PSSecurityException",
            "UnauthorizedAccess",
            "拒绝访问",
            "Access is denied",
            "权限",
        ]) {
            "Windows 阻止了这次操作。请检查文件夹的写入权限和管理脚本的运行权限。"
        } else if action == Action::Update
            && has(&[
                "GitHub",
                "github",
                "连接",
                "网络",
                "超时",
                "远程",
                "timed out",
                "解析",
                "HTTP",
            ])
        {
            "暂时无法获取更新。请检查网络，稍后再试，也可以使用本地管理包安装。"
        } else {
            "请刷新并检查当前安装状态。若仍然失败，可复制下方的原始日志来排查原因。"
        };
        Self {
            title: format!("{}未完成", action.label()),
            body: hint.into(),
            warning: true,
            log,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summaries_keep_diagnostics_separate() {
        let core = Core::Installed {
            id: "local".into(),
            version: "v1.1.2".into(),
            parked: true,
        };
        let log="当前状态  已关闭    已核对 25 个核心文件\r\nDLL SHA-256  abc\r\n其他着色器正在使用 DLL\r\n游戏转储  2026-01-01 x.dmp".to_string();
        let report = Report::done(Action::Status, log.clone(), Some(&core));
        assert!(report.title.contains("已停用"));
        assert!(report.body.contains("25 个") && report.body.contains("切换并启用"));
        assert!(report.body.contains("1 条") && !report.body.contains("SHA"));
        assert_eq!(report.log, log);
        let failed = Report::failed(
            Action::Install,
            "操作停止  请先保存并完全退出 GMod 和本机服务端。".into(),
        );
        assert!(failed.body.contains("保存游戏进度"));
        assert!(
            Report::failed(Action::Update, "操作停止  回退不完整。".into())
                .body
                .contains("不要启动游戏")
        );
    }
    #[test]
    fn overwrite_list_excludes_unrelated_paths() {
        let log = "以下旧版本遗留文件\r\nC:\\old.txt\r\n警告: 以下文件已修改或与发行包不匹配\r\nC:\\game files\\game_shader_dx9.dll\r\n将覆盖 上面列出的文件";
        assert_eq!(affected_files(log), ["着色器主文件    game_shader_dx9.dll"]);
    }
}
