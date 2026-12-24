# StockFlow — 构建、部署与维护指导

版本 1.0｜Windows x64 单 EXE 便携部署｜本文件描述实现目标与验收步骤，非已经编译的软件。

## 1. 发布形态

对用户分发 `StockFlow.exe` 一个文件。前端 HTML/CSS/JS、图标等资源通过 rust-embed 编译进 EXE，Rust 后端与 SQLite 链接在程序内，迁移亦编译嵌入。首次运行自动创建独立可写数据目录；数据不是嵌入 EXE，升级不会替换业务库。不安装 Node.js、Rust、外部数据库、Electron、Tauri、ASP.NET、Docker 或 Nginx。

```text
StockFlow/
  StockFlow.exe
  config.toml
  data/
    stockflow.db
    stockflow.db-wal   # SQLite 运行期间可能出现
    stockflow.db-shm
  backups/
    manifest.json
    stockflow_20261224T020000Z.db
  logs/
    stockflow.log
```

默认数据根 = EXE 所在目录（std::env::current_exe 推导及规范化），不依赖当前工作目录；必须处于本机可写磁盘。若放 Program Files、只读目录或网络共享，给出移动到用户可写目录的明确错误，不悄悄创建新库。主机用户应通过 Windows ACL 限制数据、配置、备份权限；备份含密码哈希、会话及业务敏感信息，不应公开。需要切换目录时完整停服并迁移数据，不仅移动 EXE。数据库不得放 OneDrive、共享盘、NAS 路径。

## 2. 开发机准备与兼容性门槛

目标 x86_64-pc-windows-msvc；推荐在 Windows 原生 CI/开发机编译发布。安装并验证 Rust stable（实际 toolchain pin 到 rust-toolchain.toml）、MSVC C++ Build Tools、Windows SDK、与 Vite/React 兼容的 Node LTS。记录真实版本，不把版本猜测当验证。

```powershell
rustc --version
cargo --version
rustup target add x86_64-pc-windows-msvc
node --version
npm --version
```

必须查询官方文档/许可证/peer dependencies，完成以下矩阵并将结果写 docs/DEPENDENCY_VALIDATION.md。

| 组合 | 验证方法 | 通过条件 |
|---|---|---|
| React + HeroUI + Tailwind CSS + Vite + TS | 查官方安装文档、npm peer dependencies；真实 Button/Input/Dialog/主题 | npm ci 无强制覆盖，类型检查/生产构建 |
| TanStack Table + React | 最小表格、manual pagination、键盘和主题 | 实际三种状态、数据/排序正确 |
| Axum + Tokio + tower-http + session store | 查看 crate feature/版本；启动、cookie、请求中间件、测试 | cargo check/test --locked 无冲突 |
| SQLx + SQLite | 检查 bundled SQLite/静态链接 feature，执行迁移、WAL、STRICT、备份、并发 | Windows 实机 DB 与 feature 确认，不依赖外置 sqlite3.dll |
| rust-embed + Vite dist | compile release，移走 dist，离线打开页面和刷新子路由 | HTML/JS/CSS/图标都正常，未知资源/API 404 |
| tray-icon + Windows 消息循环 | 主线程创建托盘、Tokio 后台服务、菜单与退出 | 无命令行窗口（正式版），菜单可用，无僵尸服务 |
| Excel crates | 模板中文/日期/整数、公式拒绝、体积限制、回读 | 13 行样例与 9 SKU 对账 |
| MSVC CRT 与第三方链接 | 检查 EXE 依赖（dumpbin /DEPENDENTS 等）并在干净 Win10/11 x64 运行 | 单 EXE 不依赖额外安装运行时；如依赖缺失修复或明确阻塞 |
| 认证与安全依赖 | 维护状态、审计、许可证检查（npm audit / cargo audit 可在开发环境） | 无未处理高危依赖；记录其他风险 |

锁定 package-lock.json、Cargo.lock 和构建工具链；考虑 .cargo/config.toml 设置 x64-msvc 静态 CRT（-C target-feature=+crt-static），但仅在真实依赖构建和干净机测试通过时采用，不能保证所有 crate 都兼容；若发现动态非系统 DLL 必须修复，单 EXE 目标未达成时不得交付为已完成。

## 3. 开发流程

开发后端可指定 --dev 或配置使用独立数据目录、127.0.0.1 与测试端口。开发前端通过 Vite proxy /api 指向后端本机，不为开发放开生产 CORS。Dev 构建可读磁盘资源，release 必须嵌入。初始化和测试用户只针对测试库。

建议实现脚本（下方内容为目标脚本框架，需按实际项目 package scripts 验证调整）。PowerShell 各命令失败即退出；使用绝对脚本根目录、检查 LASTEXITCODE；不要在未验证的目录递归清理。

```powershell
# scripts/build.ps1  (示意，正式项目需实现并测试)
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
function Run-Native([string]$Program, [string[]]$Params) {
    & $Program @Params
    if ($LASTEXITCODE -ne 0) { throw "$Program failed: $LASTEXITCODE" }
}
Push-Location (Join-Path $Root "frontend")
try {
    Run-Native "npm.cmd" @("ci")
    Run-Native "npm.cmd" @("run","lint")
    Run-Native "npm.cmd" @("run","typecheck")
    Run-Native "npm.cmd" @("run","test:ci")
    Run-Native "npm.cmd" @("run","build")
    if (!(Test-Path "dist/index.html")) { throw "Missing Vite dist" }
} finally { Pop-Location }

Push-Location (Join-Path $Root "backend")
try {
    Run-Native "cargo" @("fmt","--check")
    Run-Native "cargo" @("clippy","--locked","--all-targets","--","-D","warnings")
    Run-Native "cargo" @("test","--locked")
    Run-Native "cargo" @("build","--release","--locked","--target","x86_64-pc-windows-msvc")
} finally { Pop-Location }

$Release = Join-Path $Root "release"
New-Item -ItemType Directory -Force $Release | Out-Null
$Exe = Join-Path $Root "backend/target/x86_64-pc-windows-msvc/release/stockflow.exe"
if (!(Test-Path $Exe)) { throw "Missing EXE" }
Copy-Item $Exe (Join-Path $Release "StockFlow.exe") -Force
Get-FileHash (Join-Path $Release "StockFlow.exe") -Algorithm SHA256
```

实际 package scripts 必须定义 lint/typecheck/test:ci/build，Cargo binary 名与 target-dir 应保持脚本一致。build.rs 对 dist 及嵌入目录变化设 rerun-if-changed，并验证 dist/index.html 存在；用 rust-embed release 特性/实际 API 验证产物嵌入。前端开发包资源变更后重新 build。release nightly 优化、LTO、strip、压缩等仅在兼容性/调试/杀毒测试后启用；避免 UPX 等可能误报的打包方式。正式 Windows 应用使用 windows_subsystem 配置（release GUI），保留 --console/诊断渠道或日志，以便错误可见。嵌入自制 ICO、版本资源，签名可选；未签名 EXE 可能触发 SmartScreen，不指导用户关闭安全防护。

release.ps1 负责调用 build、验证 release 资源、执行 Windows smoke/E2E、生成 SHA-256、版本、Git commit、构建环境与许可证清单；检查分发物仅 EXE（校验和和发布说明可作为单独文本交付，不是运行依赖）。

## 4. 首次启动、托盘与局域网

流程：
1. 双击 StockFlow.exe；创建单实例互斥标识，检查数据路径与配置，初始化日志。
2. 若数据库已存在且有迁移，先安全备份，再执行迁移；失败则退出或仅本机维护模式，不开放业务服务。
3. 未初始化只监听 127.0.0.1，打开本机一次性初始化页，设置管理员用户名/密码。token 由本机启动器安全传递，不记录，不提供默认密码，不接受远端创建。
4. 启动健康后自动打开默认浏览器（主机）；若浏览器打开失败，在托盘显示复制本机地址。初始化完成后本机确认是否启用 LAN。
5. 启用 LAN 后监听 0.0.0.0（可配置到指定网卡；不启用 IPv6 除非另验证）；默认端口 8080。展示本机 URL 与各选定 LAN IPv4 URL。仅可信专用网络允许明文 HTTP；提示 HTTPS/受控加密网络方案。
6. 托盘菜单：服务状态（实际 health）、打开管理系统、复制本机/LAN 地址（多网卡选择）、打开数据目录、备份数据库（本机发起需身份确认或由已授权 Web 页面操作）、服务设置、开机自启（默认关闭，显式用户勾选）、退出。重启可通过有界优雅退出后可靠重启；不要实现成强制杀进程。
7. 关闭浏览器不关闭服务；托盘退出提示其他人断开，停止接受请求、等待事务、关闭连接和日志。

本机访问示例：http://127.0.0.1:8080
局域网访问示例：http://192.168.1.100:8080（以托盘显示的实际 IP 为准）

### 防火墙和网络

- 其他客户端与主机在互通的同一局域网，无 AP/client isolation，否则无法访问。
- 若 Windows Defender 防火墙阻止，用户/IT 管理员仅授权专用网络、LocalSubnet、指定 TCP 端口及程序路径。禁止自动关闭防火墙、公共网段开放、UPnP/路由器端口转发。
- 网络规则由本机管理员手动确认，不使 StockFlow 必须管理员运行。示例（经授权，以管理员 PowerShell 运行并替换路径/端口；受组织策略约束时交 IT 处理）：
```powershell
$Exe = "C:\StockFlow\StockFlow.exe"
New-NetFirewallRule -DisplayName "StockFlow LAN" -Direction Inbound -Action Allow `
  -Program $Exe -Protocol TCP -LocalPort 8080 -Profile Private -RemoteAddress LocalSubnet
```
  若路径/端口变更，应删除旧规则并建立新的准确规则。不得在公共网络开放；不可信 LAN 要使用经验证的 HTTPS 配置和受信任证书（不静默忽略浏览器证书错误），或经组织批准的加密网络方案。
- 可由路由器配置 DHCP 保留（不要硬编码主机 IP）；如端口占用，程序提示并支持从配置改端口；不可自动停止其他进程。主机常开，避免自动休眠；重启后通过用户选择的登录启动项启动（不是无人值守 Windows Service）。
- 健康检查：本机浏览器打开 /api/v1/health；从另一台 LAN 电脑访问真实地址，检查防火墙、网卡、同网段及 Host 白名单。不得以开放所有网段为故障修复手段。

## 5. 备份与恢复

- 自动每日 02:00（业务时区），启动时补做错过的一次；默认保留最近 14 份已验证自动备份。手动备份由管理员认证触发，升级前强制快照独立保留，不受普通轮换删除。避免备份并发执行；磁盘不足给出错误并保留旧备份。
- 活跃 WAL 数据库不得直接复制 .db、-wal、-shm。使用 SQLite Backup API 或 VACUUM INTO 新临时文件，确保调用位于适当连接与事务边界；完成后关闭快照连接，PRAGMA integrity_check、foreign_key_check、业务对账、计算 SHA-256，再原子命名并更新 manifest。只删除已验证保留策略外文件。失败不标为成功。
- 备份与数据库同一硬盘不防硬盘损坏，管理员需定期复制已完成的一致性快照到受保护的另一磁盘；不得同步活动数据库。备份含用户、权限及会话，敏感下载仅管理员、HTTPS 或本机；文件名由后端生成，限制路径。
- 恢复只能本机离线操作（首版提供经过测试的 CLI 子命令如 `StockFlow.exe --restore <path>` 或本机恢复工具，不能经 LAN 无确认恢复）。必须先停止原服务并获取单实例维护锁，校验备份文件的 schema 兼容、摘要和完整性，保留当前数据库一致性备份。关闭所有连接、确认不再有活跃 WAL，再将旧 DB 及 sidecar 作为一组移到恢复留存目录，使用临时副本原子替换主库，禁止将旧 WAL 附加到恢复 DB。启动迁移、对账、撤销恢复库内所有 session、要求重新登录、写恢复审计及本机日志。若失败则恢复旧快照并报告。
- 禁止自动恢复覆盖现库；管理员确认备份时间及会丢失该时间后的变更。每次发布至少一次恢复演练（包含 WAL 写期间备份、恢复读写）。

## 6. 升级

1. 通知 LAN 用户暂停操作，托盘退出旧程序并确认进程和连接已关闭。
2. 使用旧版程序生成已校验备份，保留旧 EXE；同时保留配置文件副本。
3. 替换 EXE（同目录），不要覆盖 data/backups/logs/config。新版本启动时识别迁移版本，升级前再次按需备份，执行嵌入式 SQLx migration。
4. 健康、登录、台账对账、角色、Excel 导出和一笔可控测试库操作验证。若迁移失败禁止对外监听业务路由，不清空库；记录错误。
5. 回退不得直接用旧 EXE 打开新 schema。停服后经确认恢复升级前数据库与旧 EXE，注明升级后可能丢失的变更。
6. 版本号、依赖锁、变更日志、受支持 schema 与 Windows 版本写发布说明。

## 7. 验收清单（发布阻断项）

| ID | 场景 | 通过标准 |
|---|---|---|
| R01 | Windows x64 干净机，无 Node/Rust/数据库/额外运行时安装 | 双击单 EXE 成功；不需要 dist、外置 DLL（系统自带 DLL 除外） |
| R02 | 断互联网 | 静态资源完整，登记/查询/账号/Excel 全部正常 |
| R03 | 首次初始化 | 仅 loopback 可创建管理员，远端无法抢占；初始化后 token 失效 |
| R04 | LAN 两台客户端 | 同一数据、独立会话、实时刷新，无跨域或 Host 绕过 |
| R05 | 8080 被占用、目录不可写、数据库损坏 | 明确提示，既有数据未被覆盖、不杀其他程序 |
| R06 | 第二次双击、关闭浏览器、托盘退出 | 单实例、后台继续服务、优雅退出，无僵尸写进程 |
| R07 | 浏览器刷新 /inventory、直接 /assets/坏路径、/api/v1/未知 | SPA 正确回退；静态 404；API JSON 404 |
| R08 | 全量 PRD 样例与并发、幂等、冲销 | 211 + 45 − 34 = 222，所有 SKU 对账；并发不负库存 |
| R09 | 非授权 API、CSRF、跨 Origin、禁用会话 | 正确 401/403，无库存写入，安全错误不泄密 |
| R10 | 活跃 WAL 备份、恢复、升级旧库 | 完整性和对账通过，恢复要求重新登录，旧数据保留 |
| R11 | 导入坏表、超大文件、重复文件 | 预检准确、体积限制、原子回滚、重复不加库存 |
| R12 | 深浅色、桌面/手机、中文路径 | 页面可操作、无截断关键操作；中文/空格目录可运行 |
| R13 | 依赖安全、许可证、包体与延迟 | 兼容矩阵完整，实际指标记录，未解决高危问题阻断发布 |
| R14 | HTTP LAN 风险确认与防火墙 | 未授权不开放；公共网络不放行；HTTPS 选项需真实测试才宣称可用 |

提交 docs/RELEASE_VALIDATION.md：机器 OS/build、测试时间、Git SHA、EXE SHA256、大小、内存、启动时间、延迟、每项 PASS/FAIL/未测试及证据；禁止把设计文档、Linux 测试或脚本示意等同于 Windows 实际验证。
