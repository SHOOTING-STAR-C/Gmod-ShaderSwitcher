# GMod 着色器切换器

Windows 独立程序，使用 Rust 编写。配置和文件备份保存在
`%LOCALAPPDATA%\ShaderSwitcher`，按游戏目录分别保存。

## 下载

在 [GitHub Releases](https://github.com/SHOOTING-STAR-C/Gmod-ShaderSwitcher/releases/latest) 直接下载 ShaderSwitcher.exe。校验文件为 ShaderSwitcher.exe.sha256。

## 使用

打开 `ShaderSwitcher.exe`。程序会从 Steam 库查找 GMod，也可以手动选游戏目录。
已安装的 Gmod-lilToon 会根据安装记录和文件哈希自动识别。
程序会查询 GitHub 正式发布，点击更新提示可打开发布页。

其他着色器可通过「添加着色器」从解压目录导入。已经安装的着色器可保存当前文件，
并按提示选择需要一起保存的贴图、额外 DLL 或专用文件夹。更新时给已有着色器添加新版。

导入目录应使用游戏根目录布局，包含 `bin/win64/game_shader_dx9.dll`。
程序读取 `bin/win64` 下的 DLL 和 MTZ，以及 `garrysmod` 下的 shaders、addons、
materials、lua。请选择只包含该着色器文件的目录。

切换前请退出 GMod 和本机服务端。程序会备份当前文件；切换失败时会尝试恢复。
意外中断后，重新打开切换器会自动尝试恢复。

## 启动时选择

在 Steam 的 GMod「属性 → 常规 → 启动选项」中填入实际路径，例如

```text
"E:\Tools\ShaderSwitcher.exe" --launch %command%
```

选择版本后点击「用这个启动」。删除这条启动选项可恢复原来的启动方式。
直接运行游戏 EXE 不会显示选择窗口。

## 编译

安装 Rust stable 和 Windows MSVC 构建工具后，运行 `build.cmd`。
生成的程序位于 `target/release/shader-switcher.exe`。
