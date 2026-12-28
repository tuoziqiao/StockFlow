# P0 依赖验证

2026-12-24 · Windows NT 10.0.26300 x64 · Git 2.52.0.windows.1。原目录只有六份指导文档，无 Git 和锁文件。已 git init，未提交。Visual Studio 18 Community，MSVC 14.52.37025，SDK 10.0.26100.0。cl/link 不在普通 shell PATH，vswhere 已定位工具集，实际 Cargo 链接成功。

Rust 默认 stable 1.99.1，项目 rust-toolchain.toml 选已安装的 1.100.1，x86_64-pc-windows-msvc。Node 24.11.1，npm 11.6.2。以 frontend/package-lock.json、backend/Cargo.lock 和实测为准。许可证来自 npm 锁文件和 cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc。下列双许可均可选 MIT 或 Apache-2.0。

## 前端

|依赖与许可|组合及证据|
|---|---|
|[React](https://react.dev/learn/typescript) / DOM 19.3.1 MIT，[HeroUI](https://www.heroui.com/docs/react/getting-started/quick-start) react / styles 3.2.9 Apache-2.0|免费组件 Button、Input、[Modal.Dialog](https://heroui.com/docs/react/components/modal)，CSS 引入顺序为 Tailwind、HeroUI、语义变量。HeroUI 要求 React / DOM ≥19、Tailwind ≥4。自动解析 react-aria 3.54.0、react-aria-components 1.23.0、@internationalized/date 3.12.4，满足 ^3.54.0、^1.23.0、^3.12.4，三者均为 Apache-2.0。|
|[TanStack React Table](https://tanstack.com/table/v8/docs/guide/pagination) 8.21.3 MIT|采用 v8 稳定接口，React / DOM ≥16.8。真实探针历史全量按检查序号倒序、筛选后切页，手动分页、稳定 ID。仅此页面保留本地观测记录，业务表仍需服务端分页。|
|[Vite](https://vite.dev/guide/) 8.4.6、[Tailwind 与 Vite 插件](https://tailwindcss.com/docs/installation/using-vite) 4.3.5 MIT，[TypeScript](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-6-0.html) 6.0.3 Apache-2.0|插件支持 Vite ^5.2 / 6 / 7 / 8，Node 24 满足 Vite 要求。strict 应用类型检查，skipLibCheck 跳过第三方声明内部检查。@types/react 19.3.4、@types/react-dom 19.3.0 MIT。|
|ESLint 10.17.0、typescript-eslint 8.77.0、Vitest 4.1.12 MIT，[Playwright](https://playwright.dev/docs/browsers) 1.66.1 Apache-2.0|仅开发机 lint、单测与系统 Edge 自动化，不随 EXE 分发。Vite 仅打包浏览器资源，未分别测各运行库增量。|

核对上游发布记录入口 [React](https://github.com/facebook/react/releases)、[HeroUI](https://github.com/heroui-inc/heroui/releases)、[Table](https://github.com/TanStack/table/releases)、[Tailwind](https://github.com/tailwindlabs/tailwindcss/releases)、[Vite](https://github.com/vitejs/vite/releases)。npm view 与 npm ci --strict-peer-deps 验证安装，没有强制覆盖。npm audit 初次返回 0 个已知漏洞。HeroUI styles 固定依赖已弃维护的 tw-animate-css 1.4.0 MIT，P0 本机试验暂接受，发布前复核上游替换。Vite 报 HeroUI 的 use client 模块指令警告，当前为纯浏览器渲染，无服务端组件。

## Rust

|依赖及许可|功能、限制和体积影响|
|---|---|
|[Axum](https://docs.rs/axum/0.8.9/axum/) 0.8.9、[Tokio](https://docs.rs/tokio/1.55.0/tokio/) 1.55.0、[tower-http](https://docs.rs/tower-http/0.6.11/tower_http/) 0.6.11 MIT，serde_json 1.0.157 双许可|Tokio 多线程运行时、TCP、同步、计时。Tower 响应头层与 JSON 编码进入运行时，复用 Axum 依赖。|
|[Tower](https://docs.rs/tower/latest/tower/) 0.5.3、[tower-sessions](https://docs.rs/tower-sessions/0.15.0/tower_sessions/) 0.15.0 MIT，tempfile 3.27.0 双许可|测试专用 oneshot、MemoryStore、临时文件，测试代码不进发行程序。验证 HttpOnly、Strict 及二次请求读取，未验证 SQLite 会话、轮换和撤销。|
|[SQLx](https://docs.rs/sqlx/0.9.1/sqlx/) 0.9.1 双许可|关闭默认 feature，选 runtime-tokio、sqlite-bundled、migrate、macros。cargo tree --locked -e features -i libsqlite3-sys 确认 0.40.0 bundled，SQLite 3.54.1 编入 EXE。未选外置 DLL。|
|[rust-embed](https://docs.rs/rust-embed/8.14.0/rust_embed/) 8.14.0 MIT|build.rs 监听 dist，release 嵌入原始资源。调试版可读磁盘。|
|[tray-icon](https://docs.rs/tray-icon/0.29.0/tray_icon/) 0.29.0、[windows-sys](https://docs.rs/windows-sys/0.61.2/windows_sys/) 0.61.2 双许可|关闭 Linux 默认 feature，使用 Win32 消息循环与系统 API 绑定，不增加独立 GUI 运行时。服务设置复用 windows-sys 的 Controls、Input_KeyboardAndMouse 绑定和系统 Common Controls v6，支持主题控件、文本边距和输入框联动。应用清单嵌入 EXE，无额外分发文件，体积增量和实际外观未测。原生菜单检查依赖当前版本窗口类名，升级须重测。|

发布记录 [Axum](https://github.com/tokio-rs/axum/releases)、[Tokio](https://github.com/tokio-rs/tokio/releases)、[SQLx](https://github.com/launchbadge/sqlx/releases)、[Tower HTTP](https://github.com/tower-rs/tower-http/releases)、[Session](https://github.com/maxcountryman/tower-sessions/releases)、[tray-icon](https://github.com/tauri-apps/tray-icon/releases)。未单独测各 crate 的链接增量。实际命令、退出码、总体积与风险见 [P0 报告](P0_REPORT.md)。

Argon2id 和随机令牌库在 P1 选定前须再查维护状态、许可、审计及成本。Excel 两库留至 P4 引入前验证模板、中文、日期、整数、公式拒绝、解压预算与 9 SKU / 13 行回读。上述组合未参与 P0 编译，无通过结论。

## P1 增量（仅解析与审计，未编译、未测试）

本次 npm install --package-lock-only --ignore-scripts --strict-peer-deps 更新前端锁，npm audit 报告 0 个已知漏洞。Cargo metadata 按 x86_64-pc-windows-msvc 解析并更新 Cargo.lock，随后使用 --locked --offline 读取元数据。cargo-audit 0.23.0 加载 1691 条公告，扫描 253 个依赖，未报告已知漏洞。这些记录不证明运行时兼容性或安全验收通过。

|版本与许可|用途和影响|
|---|---|
|[argon2 0.5.3](https://docs.rs/argon2/0.5.3/argon2/)、[getrandom 0.4.4](https://docs.rs/getrandom/0.4.4/getrandom/)、sha2 0.11.3，均 MIT 或 Apache-2.0。subtle 2.6.1 BSD-3-Clause|Argon2id v19 初始参数 m=65536 KiB、t=3、p=1，16 字节随机盐。两项并行的密码工作区预算约 128 MiB，未测实机耗时或峰值。getrandom::fill、摘要和常量时间比较用于令牌。参考 [OWASP 密码存储指南](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)。|
|serde 1.0.230、toml 1.2.3+spec-1.1.0、time 0.3.55，均 MIT 或 Apache-2.0|严格配置、请求字段、UTC RFC3339 秒精度时间和会话时限，直接链接。|
|tracing 0.1.45、tracing-subscriber 0.3.24 MIT，windows-sys 0.61.2 MIT 或 Apache-2.0|文件日志、Win32 文件系统与盘符识别。复用现有系统绑定。|
|[TanStack React Query 5.108.9](https://tanstack.com/query/latest/docs/framework/react/installation) 和 query-core 5.108.9 MIT|React peer 为 ^18 或 ^19，项目 React 19.3.1。用于会话和授权列表的内存缓存及失效，进入前端 JS。|
|[SQLx 0.9.1](https://docs.rs/sqlx/0.9.1/sqlx/struct.Pool.html) 既有依赖|按数据库文档使用自有 SQLite sessions 表和 begin_with，在同一事务内完成授权、业务写入和失效。P0 tower-sessions MemoryStore 仅用于原兼容性测试。|

新增 Rust 代码、迁移、JS 和 CSS 会改变 EXE 体积，本轮未测增量。P0 二进制大小、内存和浏览器证据不可用于 P1。完整自测步骤见 [P1 开发报告](P1_REPORT.md)。

## Windows 安装器

打包机使用 [NSIS 3](https://nsis.sourceforge.io/) 生成中文安装向导和卸载程序。本机注册表显示版本为 3.13。根据安装目录下的 COPYING，NSIS 主体采用 zlib/libpng 许可，LZMA 压缩模块采用 CPL 1.0。分发包增加安装器及卸载器代码，客户端无需安装 NSIS。按用户要求未运行 `.\build.cmd`，安装包大小、安装、升级和卸载均待自测。

## Windows 图标资源

构建脚本使用 [winresource 0.1.34](https://docs.rs/winresource/0.1.34/winresource/)（MIT，仅构建期）将 `backend/jht.ico` 写入 EXE，快捷方式引用第一个图标。NSIS 安装器与卸载器使用同一份资源。ICO 源文件为 73,342 字节，客户端无需额外运行库。按用户要求未编译或打包，最终体积变化及 Windows 显示效果待自测。
