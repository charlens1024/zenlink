# ZenLink 项目分析报告

> 分析对象：`F:\CodeSpace\AI\zenlink-main`
> 上游基线：ZenLink v2.5.17（GPL-3.0，作者 Zenvy Zenshiro）
> 分析时间：2026-12-07
> 说明：这是**本地改动版**源码树，不是干净的仓库快照（无 `.git`）。

---

## 一、一句话结论

**ZenLink 是一个用 Rust 写的 Windows 手机投屏/反向控制应用**，把 iPhone / iPad / Android 的屏幕投到 PC 上并且能反过来操作手机。全原生实现（Slint 界面 + Media Foundation 解码 + D3D11 渲染 + WASAPI 声音），**不依赖 WebView2、不依赖 Python、不需要安装 VC++ 运行库**，最终打包成单个 `ZenLink.exe`。

工程规模属于「小而密」：约 90 个 `.rs` 文件、主程序单文件 5300+ 行，但功能深度相当大（自研 ADB 协议客户端、scrcpy 控制协议、AirPlay 接收器、libusb0 驱动管理）。

---

## 二、技术栈

| 层面 | 选型 |
|---|---|
| 语言 | Rust 2021，Windows-only（大量 `#[cfg(windows)]`） |
| UI | Slint 1.18（`renderer-femtovg` + `backend-winit`），UI 用 `.slint` 声明式描述 |
| 视频解码 | Media Foundation（H.264 / HEVC），优先 DXVA 硬解 |
| 视频渲染 | Direct3D 11 flip-model 交换链 + 视频处理器（NV12→BGRA、缩放、旋转） |
| 音频 | WASAPI 共享模式，事件驱动，48kHz 立体声 s16 |
| 网络 | `ureq`（工作区依赖，**实际未使用**）、tokio（AirPlay 用） |
| 平台 API | `windows` crate 0.62（Win32 全套） |
| 加密 | RustCrypto（SHA-512、AES-128-CTR）、curve25519-dalek（Ed25519/X25519） |
| 构建 | Cargo workspace，7 个成员 crate |

---

## 三、目录与模块结构

```
zenlink-main/
├── Cargo.toml                    # workspace 定义，7 个成员
├── apps/desktop/                 # 主程序 zenlink-app → ZenLink.exe
│   ├── src/main.rs               # 5339 行，窗口/事件/状态编排中枢
│   ├── src/{apple,android,...}.rs
│   └── ui/*.slint                # app.slint 3646 行 + widgets/devices 等
└── ZenshiroDev/
    ├── crates/                   # 6 个共享库
    │   ├── zenlink-core          # 数据目录、NAL 解析、更新检查、api
    │   ├── zenlink-video         # 解码 + D3D11 渲染
    │   ├── zenlink-audio         # 抖动缓冲 + WASAPI
    │   ├── zenlink-apple         # Apple Driver / QuickTime USB / HID
    │   ├── zenlink-airplay       # AirPlay 接收器（FairPlay/RTSP/配对）
    │   └── zenlink-android       # ADB 客户端 / scrcpy 协议
    ├── resources/                # 图标、翻译(.po)、third_party(adb/scrcpy)、驱动
    ├── tooling/                  # 打包、构建脚本、AirPlay 模拟器
    └── docs/                     # ADR、审计、第三方声明
```

### 主程序 `main.rs` 的职责分布

它不是纯入口，而是承担了**应用层全部编排**，按行号可以清晰切片：

| 行段 | 内容 |
|---|---|
| 1–120 | `mod` 声明、日志初始化（文件日志 + 时间戳） |
| 168–300 | `App` 结构体（整个 UI 状态 + 各种句柄） |
| 297–1230 | 窗口几何：全屏、居中、吸附、缩放、工作区钳制 |
| 1230–1500 | 后端数据目录、偏好、驱动小结、确认对话框 |
| 1560–2200 | Android 轮询线程、编码器 UI、剪贴板、OCR |
| 2200–3200 | Android 应用列表、Wi-Fi 配对/QR、启动/停止/驻留 |
| 3200–3570 | 托盘、关闭策略、自启动、更新检查/安装 |
| 3577–5407 | `main()`：Slint 组件实例化 + 1000+ 行回调绑定 |
| 5407+ | 单元测试（窗口布局、图标、动画） |

---

## 四、五条连接路径（核心架构）

README 里说"五种连接方式"，实际是三个协议族、两种链路：

```
iPhone/iPad ──┬─ Apple Driver (idevice / CoreDevice RSD 隧道) ─┐
              ├─ Studio 有线 (QuickTime over libusb0)          ├─→ ZenLink.exe
              └─ Studio 无线 (AirPlay 接收器)                   │
                                                                │
Android ─────── adb + scrcpy server (v5.0.1) ──────────────────┘
```

| 模式 | 驱动 | 视频 | 控制 | iOS 要求 |
|---|---|---|---|---|
| Apple Driver | Apple 原生驱动 | HEVC 4–6 Mbps | 完整触摸/键盘 | iOS 17+，开开发者模式 |
| Studio 有线 | libusb0 替换 Apple 驱动 | H.264 原生分辨率 12–30 Mbps | 仅画面 | 无 |
| Studio 无线 | 无（AirPlay） | 设备原生编码流 | 仅画面 | 无 |
| Android 有线/无线 | Google adb | H.264/H.265 最高 120fps | 完整控制 | — |

**Hybrid Control** 是个巧妙的工程妥协：iOS 17–26 的 CoreDevice **不发画面**，但仍接受流请求，且只有流开着时 HID 服务才可用。所以 ZenLink 开一路丢弃数据的 CoreDevice 流来"撑住"输入通道，画面改走 AirPlay，两者并行。

---

## 五、各 crate 质量点评

### `zenlink-video` —— 设计最讲究的一块
`view.rs`(1364) + `decoder.rs`(570) + `d3d.rs`(286)。渲染线程用交换链的 frame-latency 对象等待，**每个刷新周期只 present 一次，永远取最新帧**。这个设计直接服务于 OBS：DWM 看到的是匀速窗口而非突发。注释里明确写了这个意图。

### `zenlink-android` —— 代码量最大（约 5900 行）
自己实现了 ADB host 协议客户端（不走 `adb` 命令行轮询），因此能做到低延迟和无控制台窗口。模块划分很规范，每个文件职责单一：

- `adb.rs` 协议层 / `devices.rs` 解析 / `discovery.rs` 汇总
- `mirror.rs` 起服务端读视频流 / `control.rs` 注入触摸键盘
- `encoders.rs` 智能编码器探测 / `wireless.rs` 无线配对

### `zenlink-apple` —— 复杂度最高
`usbdirect/` 子目录实现 QuickTime USB 协议（`session/wire/mux/h264`），还要管理 libusb0 驱动的安装与回滚。`hid.rs` 处理 CoreDevice HID 注入。

### `zenlink-airplay` —— 协议实现最硬核
FairPlay 签名、RTSP、mDNS 广播、pair-verify（Ed25519 + X25519 + AES-CTR）。**有完整的测试向量**（`vectors` 模块，从原 Python 接收器导出），用 `session_and_stream_keys_match_python` 锁定密钥派生逻辑不被改坏 —— 这是个好做法。

### `zenlink-audio` —— 小而完整
抖动缓冲是可移植代码且有单元测试；WASAPI 部分用事件驱动 + 自适应缓冲 + 音画同步。

### `zenlink-core` —— 有个很实用的补丁
`resolve()` 对数据目录做**写探针 + 三级回退**（环境变量目录 → exe 同级 → `%TEMP%`）。注释写明原因：部分国产安全软件（联想管家/火绒）会拦截**跨卷写入**，从 F 盘运行的程序写 C 盘任何位置都报 `os error 5`。这不是理论问题，是本机真实踩过的坑。

---

## 六、本地改动清单（相对上游 v2.5.17）

这份源码树被修改过，改动记录在两处：`.workbuddy/ZenLink-源码修改清单.md` 和 `.workbuddy/memory/2026-12-0{5,6}.md`。

### 功能新增
- **USB 自动重连**：`Prefs.auto_reconnect` + 轮询线程去重检测 Ready 设备
- **文件收藏**：`favorites.json` 持久化，左侧栏分「收藏/内置位置」
- **内置 adb**：`third_party/platform-tools/`（8MB），`find_adb()` 优先命中，不再依赖 PATH
- **左侧竖排控制栏**：8 个按钮做成**真实布局列**而非浮层

### 关键 bug 修复（两个都值得记）

**1. AMD D3D 驱动闪退**
事件日志里 13 次 `ZenLink.exe → amdxx64.dll → 0xc0000005`，偏移完全相同。根因是拖拽窗口时每帧调 `ResizeBuffers`（≈60 次/秒），叠加未消费的 flip-model 帧。改为**返回 `Resize` 让渲染循环重建交换链**，并加 100ms 限流。

**2. 跨盘写入被安全软件拦截**
就是上面说的 `zenlink-core` 回退机制 + `adb_temp_dir()` 优先用 adb.exe 同级 `tmp\`。

### 构建加速
新增 `[profile.fast]`。实测数据很诚实，也很有价值：

| 场景 | release | fast |
|---|---|---|
| 冷编译 | 784 s | 944 s（**更慢**） |
| 改 main.rs 增量 | 6–9 min | 172 s |
| 改 app.slint 增量 | — | 60 s |
| exe 体积 | 18.7 MB | 22.0 MB |

结论：fast 只对增量循环有收益，冷编译反而更慢。中途试过 `lto=false + opt-level=1`（增量降到 82s），但 exe 涨到 39.6MB，已回退。

### 后续改动（2026-12-12，v2.6 / v2.7 界面）

- `5f246bb` 最小化/还原闪退：图标化期间停止交换链churn
- `26b3852` 侧边栏折叠、沉浸模式改由舞台双击/按钮进入；`50ea7e4` 沉浸按钮移到顶栏、舞台双击=最佳大小
- `7832754` / `183428a` 拖入文件夹按原结构发送到手机
- `301b778` **设备菜单拆成「投屏 / 文件」两个列表**：同一批手机行，两套独立选中状态。投屏列表切换真正切换会话；文件列表只改抽屉浏览哪台手机，不碰投屏（`App.rail_tab` / `App.file_sel`，选择高亮由 `rail_refresh` 按标签页分别计算）。设置面板改为启动即收起（`settings-open: false`）。

自检钩子 `ZL_STAGE_TEST=1` 会打印舞台几何、菜单开合后的窗口宽度，以及标签页切换结果（`STAGE-TEST tabs: ...`），无需鼠标即可回归这几处交互。

> 曾试过让窗口在菜单/抽屉滑入时向左长、把画面钉在原屏幕位置（`b5fbbe4`），实测体验更差（窗口左右挪动比画面平移更扰人），已 `9b7a57f` 回退，仍保持「窗口只向右长、左边缘不动」。

---

## 七、发现的问题

### 🔴 没有版本控制（最高优先级）
项目**没有 `.git`**。所有改动只能靠 `.workbuddy/backup/` 里两个手工备份（`2026-12-05-2130`、`2026-12-06-fastbuild`）追溯。清单自己也承认这点。

风险很实际：清单第六节明确记录了**两批改动曾让程序完全不可用、已全部回退**。这种事下次还会发生，而没有 git 就只能整体回滚。

### 🟡 磁盘占用失控
```
target/          14.02 GB
  ├─ fast         7.42 GB
  ├─ release      4.94 GB
  └─ portable-gnu 1.54 GB
整个项目         14.4 GB / 46804 文件
```
真实源码只有约 90 个 `.rs` 文件。`target/` 占 97%。`fast` 和 `release` 两套 profile 产物并存，`portable-gnu` 也留着。

### 🟡 `ureq` 是死依赖 —— ✅ 已删除
`Cargo.toml` 曾声明 `ureq = "3"`，但全仓库 `.rs` 里**零引用**。已从 `[workspace.dependencies]` 移除，`cargo check` 通过。

### 🟡 打包链路依赖单机环境 —— ✅ 已固化
`Start ZenLink.local.bat` 硬编码了 GNU 工具链：
```
RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
RUSTFLAGS=-C linker=C:\msys64\mingw64\bin\gcc.exe
```
原因是 MSVC Build Tools 装不上（UAC 被拦）。现在：
- 该文件已纳入 git 基线
- 完整说明写进 `docs/BUILD.md`（含换机清单、profile 对比实测数据、跨卷写入拦截的规避）
- exe 图标不再是问题：`apps/desktop/build.rs` 在 GNU 目标下自动改用 MSYS2 的 `windres.exe` 生成 COFF 资源对象，已实测 exe 带 32×32 图标与完整版本信息

### 🟢 已知但未修
- 发布包不含 adb：`build_portable_release.ps1` 明确不打包，`.gitignore` 也忽略了 platform-tools。

### ✅ 已修：点任务栏还原时闪退（AMD 驱动崩溃）
症状：切到后台后点任务栏图标窗口不出现，点几次就闪退。

崩溃记录（三次，三个不同的构建版本，故障偏移完全相同）：
```
Faulting module: amdxx64.dll  31.0.22028.3001
Exception code:  0xc0000005   (访问违规)
Fault offset:    0x000000000018e2ee
```
其中一次的应用版本是 `0.0.0.0`（本次改动之前的构建），所以**不是新引入的回归**，是既存问题。

根因是两件事同时发生：
1. 最小化时 `GetClientRect` 返回 `0×0`，而代码里的 `.max(1)` 把它变成 **1×1 的 swapchain**
2. 还原动画期间每帧都报告新的客户区尺寸

每帧都触发一次 `CreateSwapChainForHwnd` + 驱动的 resize 路径。而这正是 `view.rs` 里已有的注释早就指出会崩的地方（"ResizeBuffers per frame is what the AMD driver faulted on"）——维护者做了限流规避，但没覆盖最小化这条路径。

另一个让"点了没反应"更严重的原因：`set_bounds` 会调 `wait_resized()`，**阻塞 UI 线程最长 120ms**。最小化时渲染线程按设计空转，这个等待必然超时——于是每帧都卡 UI 线程，正好卡住用户想还原的那个窗口。这解释了为什么点一次没反应，用户会继续点。

修复：渲染线程在窗口最小化时空转，忽略空客户区（只应答 resize 握手）；捕获窗口（OBS/TikTok 用）隐藏时直接丢弃而非 resize；`set_bounds` 对最小化窗口不再等待握手。

验证：12 轮最小化/还原 + 120 次快速连续还原，无崩溃，内存稳定 249MB。

### ✅ 已修：Android 画面 180° 倒置
根因不是"`device_rotation` 写死 0"本身——scrcpy 下发的帧确实已经转过，那行是对的。真正的问题是**旋转设置是全局的**（`prefs.rotation`），iPhone 和 Android 共用。给倒置的安卓机设 180°，会把 iPhone 的画面一起转坏，所以只能"手动规避"。

现在 Android 有了自己的设置：
- `Prefs.android-rotation`（`auto | 0 | 90 | 180 | 270`），独立于 Apple 的 `rotation`
- 按设备持久化：`DeviceProfile.rotation`，同一台手机 USB/无线都记得
- 设置界面在 Android「画质」卡片里单独一行，工具栏旋转按钮按当前页面改对应设置
- 非法值（`45`、`180deg`、数字类型）在读取时丢弃回退 `auto`

倒置的机型现在只需在 Android 设置里转一次，之后一直保持，iPhone 不受影响。

### 🟢 代码风格问题
`main.rs` 5339 行 + `app.slint` 3646 行，单文件过大导致每次改动都触发整 crate 重编。memory 里自己也把"拆分 main.rs"列为下一步候选。

---

## 八、现有的构建产物

```
out/release/ZenLink-v2.5.17-Portable.exe     19.96 MB
out/release/ZenLink-v2.5.17-Setup-Direct.exe 19.96 MB
```
两者内容相同（同一个自安装 exe，改个名字），**均未代码签名**，所以 Windows 11 的 Smart App Control 可能拦截。清单记录的 SHA256 前缀 `035A5A5F…37B32D`，2026-12-06 22:47 生成。

---

## 九、建议（按优先级）

| 优先级 | 建议 | 状态 |
|---|---|---|
| **P0** | `git init` + 提交当前状态作为基线 | ✅ 已完成，基线 `18530e7` |
| **P1** | 清理 `target/fast` 和 `target/portable-gnu` | ✅ 已释放 2.82 GB（保留 `fast/build` 编译缓存，只删了 `fast/incremental` 等冗余） |
| **P1** | 把 `Start ZenLink.local.bat` 的内容写进文档 | ✅ 已写入 `docs/BUILD.md` |
| **P2** | 删掉 `ureq` 死依赖 | ✅ 已删除 |
| **P2** | 解决 exe 图标 | ✅ `build.rs` 在 GNU 下改用 `windres`，已实测生效 |
| **P3** | 修 180° 倒置 | ✅ Android 旋转设置独立化 + 按设备持久化 |
| **P3** | 拆分 `main.rs`（至少把 Android / 更新 / 托盘三块抽成模块） | ⬜ 未做，仍是增量编译瓶颈 |

---

## 十、总体评价

**架构清晰，技术含量高，工程质量有真实缺陷。**

优点：
- 技术选型克制且正确 —— 全原生省掉了 WebView2 和 VC++ 运行库，安装包能压到 20MB
- 协议实现是硬功夫：自研 ADB 客户端、scrcpy 控制、AirPlay FairPlay、QuickTime USB
- 关键算法有测试向量锁定（AirPlay 密钥派生）
- 注释写得很诚实，会解释"为什么这么做"而不只是"做了什么"，甚至记录了踩坑历史

缺陷：
- 无版本控制是最大风险，而且已经导致过两次"改了不能用"的事故
- 单文件过大，构建时间被拖累
- 打包依赖单机环境，可复现性差
- 磁盘管理随意（14GB 的 target）

作为一个人的个人项目，能到这个深度相当不简单。主要问题不是"写得不对"，而是**工程流程缺失**（无 git、无 CI、构建环境未固化）。
