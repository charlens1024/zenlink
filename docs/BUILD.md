# 构建环境与工具链说明

本文档固化 ZenLink 本机源码树的构建前置条件。**目的是让换人/换机也能重现构建**，因为这台机器上 MSVC Build Tools 装不上（UAC 被拦截），只能用 GNU 工具链，这套配置原先只存在于 `Start ZenLink.local.bat`（该文件已随仓库提交，但其中的绝对路径是本机专用的）。

---

## 一、工具链组成

| 组件 | 版本 / 位置 | 说明 |
|---|---|---|
| Rust 工具链 | `stable-x86_64-pc-windows-gnu` | **不是**默认的 msvc target |
| rustc / cargo | `1.100.1` | rustup 管理，`%USERPROFILE%\.cargo\bin` |
| 链接器 | `C:\msys64\mingw64\bin\gcc.exe` | MSYS2 MinGW-w64，gcc 16.2.0 |
| Cargo profile | `fast` | 日常开发用；发版用 `release` |

### 为什么不是 MSVC

MSVC Build Tools 的安装需要管理员批准，本机 UAC 被拦截，装不上。因此改用 GNU target + MSYS2 的 binutils/linker。

**副作用**：GNU 工具链缺少资源编译器 `rc.exe`，构建时会警告

```
rc.exe not found: ZenLink.exe is built without an icon
```

exe 因此**没有图标**。不影响任何功能。要修复需要安装 MSVC（带 `rc.exe`），或改用 MSYS2 的 `windres` 并配置 `slint-build` 使用它。

---

## 二、构建命令

日常开发（**推荐**，增量约 2–3 分钟）：

```powershell
cd F:\CodeSpace\AI\zenlink-main
.\Start ZenLink.bat
```

该 bat 会自动 `call "Start ZenLink.local.bat"` 注入环境变量，然后调用
`ZenshiroDev\tooling\dev\build-window.ps1`，用 `--profile fast` 编译
`zenlink-app`，最后把 exe 复制到 `target\release\ZenLink.exe`。

手动构建时，环境变量必须这样设置：

```powershell
$env:PATH = "C:\msys64\mingw64\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
$env:RUSTC_STAGE = "1"
$env:RUSTFLAGS = "-C linker=C:\msys64\mingw64\bin\gcc.exe -C link-self-contained=no"
$env:TMP = "F:\CodeSpace\AI\zenlink-main\target\tmp"   # 避开 C 盘跨卷写入拦截
$env:TEMP = $env:TMP
cargo build --profile fast -p zenlink-app
```

> **跨卷写入注意**：本机的联想电脑管家（火绒引擎）会拦截 F 盘程序写 C 盘。
> 所以 `TMP`/`TEMP` 必须指向 F 盘内的目录，否则编译中途会 `Access denied (os error 5)`。

快速语法检查（比完整构建快得多）：

```powershell
cargo check --profile fast -p zenlink-app
```

---

## 三、两个 Cargo profile

```
[profile.release]   opt-level="s"  lto=true   codegen-units=1   panic=abort   strip=true
[profile.fast]      继承 release，lto="thin"  codegen-units=16  incremental=true
```

实测数据（Xeon E-2324G，参加 `.workbuddy/memory/2026-12-06.md`）：

| 场景 | release | fast |
|---|---|---|
| 冷编译（全新 target） | 784 s | 944 s（**更慢**） |
| 只改 `main.rs` 增量 | 6–9 min | 172 s |
| 只改 `app.slint` 增量 | — | 60 s |
| exe 体积 | 18.7 MB | 22.0 MB |

**结论**：`fast` 只在增量循环上有收益；`cargo clean` 之后或改 `Cargo.toml` 之后，反而比 release 慢，因为增量缓存要从头建立。**发版必须用 `release`**。

注意 `lto` 非 `false` 时 cargo 会**忽略** `incremental`，所以 `[profile.fast]` 里的 `incremental = true` 实际不生效——这是与 LTO 的硬性互斥，不是配置错误。

---

## 四、发布打包

```powershell
.\build_portable_release.ps1 -DirectInstallerOnly
```

产出（`out\release\`）：

- `ZenLink-v2.5.17-Portable.exe` — 单文件直接运行
- `ZenLink-v2.5.17-Setup-Direct.exe` — 双击自安装，**不需要 Inno Setup**

两者内容相同，均约 20 MB，**未做代码签名**，Windows 11 的 Smart App Control 可能拦截。

`-DirectInstallerOnly` 是为了跳过本机缺失的 Inno Setup，以及非 git 仓库下会失败的 `git archive` / `Manual.zip` 步骤。

---

## 五、已知构建遗留问题

| 问题 | 状态 |
|---|---|
| exe 无图标（`rc.exe` 缺失） | 未修，需装 MSVC 或用 windres |
| 发布包不含 `adb.exe` | `build_portable_release.ps1` 有意不打包；`third_party/platform-tools/` 被 `.gitignore` 排除 |
| `Start ZenLink.local.bat` 含本机绝对路径 | 已入库，但路径是本机专用，换机需改这两行 |

---

## 六、换机清单

在新机器上从零构建，需要：

1. 装 Rust（[rustup.rs](https://rustup.rs)），然后 `rustup target add x86_64-pc-windows-gnu` 或 `rustup toolchain install stable-x86_64-pc-windows-gnu`
2. 装 MSYS2，`pacman -S mingw-w64-x86_64-gcc`，确认 `C:\msys64\mingw64\bin\gcc.exe` 存在
3. 检查/修改 `Start ZenLink.local.bat` 里的 `C:\msys64` 路径
4. 若新机器**没有**跨卷写入拦截，可以去掉 `TMP`/`TEMP` 那两行
5. 若新机器能装 MSVC Build Tools，建议改用 msvc target 并删掉 `RUSTFLAGS`/`RUSTUP_TOOLCHAIN` 两行，这样 exe 会有图标
