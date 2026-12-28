# StockFlow 小型仓库管理系统

全新安装后，默认品牌名为「仓库管理平台」。从桌面快捷方式启动后，右键单击 Windows 托盘图标，选择「打开管理系统」。首次创建管理员须在安装主机上完成。

## 局域网访问

1. 在主机托盘打开「服务设置」，勾选「允许可信局域网内的设备访问」。确认本机 IPv4 与当前使用的 Wi-Fi 或以太网网卡一致。多网卡或无法自动识别时，用 `ipconfig` 查看并填写正确的私有 IPv4。
2. 保存并确认 HTTP 明文传输提示。运行中的服务会自动重启。右键托盘选择「复制局域网地址」，例如 `http://192.168.1.100:8080`，在同一局域网的其他设备上用浏览器打开。客户端无需安装软件。
3. 若其他设备无法连接，请在主机上确认 Windows 防火墙允许该程序在专用网络上接收本地子网对所选 TCP 端口的访问。详见[网络设置](BUILD_AND_DEPLOYMENT.md#防火墙和网络)。主机 IP 变化后请更新服务设置。
4. 取消勾选并保存即可关闭局域网访问。本机仍可用 `http://127.0.0.1:8080`（默认端口）访问。服务已停止时需手动启动。

「服务设置」也可修改端口和品牌名。品牌名保存后刷新网页即可看到变化。升级时保留原有 `config.toml` 及数据库。

StockFlow 使用 React、TypeScript、Vite、HeroUI、Tailwind CSS 和 TanStack Table 构建前端，Rust、Axum、Tokio 和 SQLx SQLite 提供本机服务。Release 构建将前端资源和数据库迁移嵌入 Windows x64 EXE。

**当前阶段为 P3，待自测。** 工作台、台账、出入库、冲销、产品规格、账号与角色管理已接入本机 API。参见 [P3 页面与自测说明](docs/P3_REPORT.md) 和 [P2 库存接口](docs/P2_REPORT.md)。默认仅本机访问，可按上方步骤启用局域网。

| 目标 | 操作 |
|---|---|
| 一键联调 | 双击 [dev.cmd](dev.cmd) 或运行 `.\dev.cmd` |
| 调试 Rust 或查看构建后的页面 | [单终端调试](#单终端调试)，浏览器打开 http://127.0.0.1:8080/ |
| 生成 Windows 安装包 | 双击 [build.cmd](build.cmd) 或运行 `.\build.cmd` |
| 验证打包结果 | [冒烟测试](#冒烟测试)，运行 `./scripts/smoke.ps1` |

安装下方开发工具后，`dev.cmd` 会在缺少 Vite 时安装依赖，在缺少 dist 首页时构建前端，再启动 Vite 和 Rust Debug 服务。后端就绪后自动打开 http://127.0.0.1:5173/ 。前端支持热更新。修改 Rust 后，从托盘选择「退出仓库管理平台」即可同时停止两端，再双击启动。依赖清单变更后请重新执行下方首次准备步骤。需要分别控制两个服务时，可使用[双终端联调](#双终端联调)。

## 开发环境

使用 Windows x64。以下命令均从项目根目录执行，新开的终端也要先进入该目录。运行 `build.cmd` 时，若 `PATH` 中找不到 PowerShell 7，脚本会使用 Windows 自带的 PowerShell 5.1。

```powershell
Set-Location -LiteralPath 'C:\MyProj.Demo\小型仓库管理系统'
```

若项目在其他位置，请替换路径。开发机需要安装以下工具。

- Node.js 24 和 npm。P0 使用 Node.js 24.11.1、npm 11.6.2。
- Rustup 和 Windows MSVC 工具链。项目通过 [rust-toolchain.toml](rust-toolchain.toml) 固定 Rust 1.100.1。
- Visual Studio 或 Build Tools，选择「使用 C++ 的桌面开发」，包括 x64 MSVC 工具集和 Windows SDK。
- 运行浏览器冒烟测试还需要 Microsoft Edge 和可用的 Windows 桌面托盘。

打包机需安装 NSIS 3。脚本依次查找环境变量 `MAKENSIS` 指定的完整路径、常用安装目录和 PATH 中的 `makensis.exe`。自定义路径示例为 `$env:MAKENSIS = "D:\NSIS\makensis.exe"`。

检查环境，缺少指定 Rust 版本时执行下方安装命令。

```powershell
node --version
npm --version
rustup toolchain install 1.100.1-x86_64-pc-windows-msvc --profile minimal --component rustfmt --component clippy
rustc -vV
cargo --version
```

检查 `rustc -vV` 输出中的 `host` 是否为 `x86_64-pc-windows-msvc`。首次安装依赖需要联网，无需安装 SQLite 服务器。

## 首次准备

**首次调试必须先构建前端。** [backend/build.rs](backend/build.rs) 会读取 `frontend/dist/index.html` 并检查资源引用。即使打算使用 Vite 热更新，也要先生成一次 dist。直接使用一键打包脚本时可跳过这一步。

```powershell
npm.cmd --prefix frontend ci --strict-peer-deps
npm.cmd --prefix frontend run build
```

依赖锁文件更新后重新执行 `npm ci`。如果工作区已有 P0 的 dist，也要重新构建，以免看到旧版服务检查页。

## 双终端联调

适合同时修改前后端。先完成首次准备，再开两个 PowerShell 终端。

**终端 A · 启动 Rust 后端**

```powershell
cargo run --manifest-path backend/Cargo.toml --locked -- --dev
```

**终端 B · 启动 Vite 热更新**

```powershell
npm.cmd --prefix frontend run dev
```

打开 **http://127.0.0.1:5173/**。Vite 将 `/api` 转发到 `http://127.0.0.1:8080`。请使用 `127.0.0.1`，不要换成 `localhost`。后端仅在 Debug 构建带 `--dev` 时接受 Vite 的 Host 和 Origin。

- 修改 React、TypeScript 或 CSS 后查看 5173 页面。8080 提供上次构建的 dist，不会跟随 Vite 热更新。
- 修改 Rust 后，从托盘选择「退出仓库管理平台」，再重跑终端 A 的命令。终端 B 可保持运行。
- 停止前端时，在终端 B 按 `Ctrl+C`。关闭浏览器不会停止后端。

## 单终端调试

只调试后端或检查同源页面时，完成首次准备后直接运行以下命令。

```powershell
cargo run --manifest-path backend/Cargo.toml --locked
```

手动打开 **http://127.0.0.1:8080/**。修改前端后，重新执行 `npm.cmd --prefix frontend run build` 并刷新页面。

需要在 IDE 里打断点时，可先生成 Debug 程序，再用支持 Windows MSVC 的调试器启动它，或附加到已经运行的 `stockflow.exe` 进程。

```powershell
cargo build --manifest-path backend/Cargo.toml --locked
```

默认调试目标为 `backend\target\debug\stockflow.exe`。配合 Vite 时给调试目标传入程序参数 `--dev`。后端启动、请求校验和认证逻辑分别位于 [main.rs](backend/src/main.rs)、[middleware.rs](backend/src/middleware.rs) 和 [auth.rs](backend/src/auth.rs)。

## 首次登录与数据位置

1. 打开对应的本机页面。首次运行会显示「创建管理员」。
2. 右键系统托盘图标，选择「复制本机初始密码」，在创建管理员页面粘贴 32 位一次性初始化码。
3. 填写登录账号、展示名和 6 至 128 个字符的密码，创建管理员后登录。系统没有默认账号密码。初始化前重启程序会更换初始化码。

配置、日志和数据库都以 **EXE 所在目录** 为基准。默认路径如下。

| 文件 | Debug 调试 | 安装版（相对安装目录） |
|---|---|---|
| 配置 | `backend/target/debug/config.toml` | `config.toml` |
| 数据库 | `backend/target/debug/data/stockflow.db` | `data/stockflow.db` |
| 运行日志 | `backend/target/debug/logs/stockflow.log` | `logs/stockflow.log` |

两个目录默认使用独立数据库，因此可能需要分别初始化。**执行 `cargo clean` 会删除默认 target 目录中的调试数据。** 重要数据请先停服并完整备份。不要将活动数据库放在共享盘或云同步目录中。

## 一键打包

发布新版本只需修改 [backend/Cargo.toml](backend/Cargo.toml) 的 `[package]` 下的 `version`。例如设置 `version = "1.0.0"` 后，安装包为 `release\StockFlow-Setup-1.0.0.exe`。打包时由 `cargo check` 自动同步 `backend/Cargo.lock`，后续 Clippy、测试和发布构建使用 `--locked`。

先退出正在运行的 StockFlow，并停止 Vite，避免 Windows 文件占用。在项目根目录执行。

```powershell
.\build.cmd
```

[build.ps1](scripts/build.ps1) 会依次执行前端依赖安装、lint、类型检查、单测和生产构建，然后执行 Rust 格式检查、`cargo check`、Clippy、测试和 x64 MSVC Release 构建。任一步失败都会中止。通过后调用 NSIS 3 生成 **`release\StockFlow-Setup-<版本号>.exe`** 并打印安装包 SHA-256。

将安装包复制到主机并双击安装。默认安装在当前用户的 `%LOCALAPPDATA%\Programs\StockFlow`，同时创建桌面和开始菜单快捷方式。安装完成后可选择启动。安装包仅包含程序文件，配置和数据库在首次启动时创建。

升级前从托盘退出并备份数据，使用同一 Windows 账号安装到原目录。卸载保留运行时产生的数据。原便携版的数据位于旧 EXE 旁，安装器不会自动迁移。

## 冒烟测试

先完成一键打包，退出普通实例，再运行以下命令。不要与前端构建同时执行。

```powershell
./scripts/smoke.ps1
```

[smoke.ps1](scripts/smoke.ps1) 将 EXE 复制到独立测试目录，临时重命名 dist，使用随机回环端口启动服务并打开 Edge。**需在 3 分钟内在测试实例的托盘选择「复制本机初始密码」，粘贴到浏览器首栏。** 其余测试账号和密码由脚本填写。测试结束后脚本会尝试退出服务并恢复 dist。

## 常见问题

| 现象 | 处理方式 |
|---|---|
| Rust 构建找不到 dist 或 index.html | 回到项目根目录执行首次准备的两条命令。 |
| 5173 页面请求失败或返回 403 | 确认终端 A 使用了 `-- --dev`，浏览器地址为 `127.0.0.1:5173`。检查 [Vite 代理](frontend/vite.config.ts) 是否指向实际后端端口。 |
| 8080 端口被占用 | 先检查是否已有托盘实例。需要改端口时，退出后修改 EXE 旁 `config.toml` 的 `[server]` 下的 `port`，重启服务。联调时还要同步修改 Vite 代理目标并重启 Vite。 |
| 双击后没有打开网页 | P3 需手动打开本机地址。可访问 http://127.0.0.1:8080/api/v1/health 检查默认端口的服务状态。启动失败时查看 EXE 旁同名 `.log`。 |
| 打包失败但目录中仍有 EXE | 可能是上次构建遗留。检查脚本的首个失败命令和退出码，确认本次成功输出 SHA-256 后再使用。 |

更多资料见 [P1 开发报告](docs/P1_REPORT.md)、[依赖验证](docs/DEPENDENCY_VALIDATION.md) 和 [工程规范](AGENTS.md)。
