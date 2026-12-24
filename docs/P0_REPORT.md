# StockFlow P0 开发报告

2026-12-24 · Windows x64 开发机 · 本阶段原型门槛通过。P1 未启动，不具备业务上线条件。

## 复现

在项目根目录使用 PowerShell 7，工具链见 [依赖矩阵](DEPENDENCY_VALIDATION.md)。构建需联网安装依赖，浏览器测试使用本机 Edge。不要在构建同时运行冒烟脚本，测试会暂时重命名 frontend/dist 并在 finally 恢复。

```powershell
./scripts/build.ps1 -StaticCrt
./scripts/smoke.ps1
```

本机体验可双击 [StockFlow.exe](../release/p0/StockFlow.exe)，手动访问 http://127.0.0.1:8080/ ，从托盘选择「退出 StockFlow」。默认端口需空闲，启动出错查看 EXE 旁 StockFlow.log。自动化使用 --smoke 临时端口及独立目录，未实测普通双击流程。此版本仅做本机探针，数据库为 EXE 旁 data/stockflow-p0.db。未创建正式库、管理员或库存样例。/inventory 仅用于验证 SPA 刷新。

## 变更与结果

- 根目录初始化 Git，新增忽略规则、Rust 工具链固定文件。保留六份原始文档，未提交、未推送。前后端各自保留锁文件。
- frontend/src 包含真实健康检查、HeroUI 按钮/输入框/弹窗、主题、TanStack 表格与最近 100 条页面内记录。frontend/tests 包含筛选排序分页单测和 Edge 测试。
- backend/src 分离 HTTP/静态资源、文件库连接、托盘和启动器。backend/tests 仅提供测试迁移和会话兼容性试验。build.rs 监听前端构建目录。
- scripts/build.ps1 -StaticCrt 通过，全部子命令退出 0，详见 [脱敏构建输出](p0-build.txt)。Vitest 1/1，Rust 2/2。PowerShell 冒烟脚本退出 0。

|检查|实测证据|
|---|---|
|SQLite|3.54.1 文件库，每连接检查 WAL、外键开启、超时 5000 ms、FULL。STRICT 拒绝文本，测试迁移运行两遍，12 个 BEGIN IMMEDIATE 写任务完成。连接池开启时 VACUUM INTO，原库与快照各回读 12 行且 integrity_check 为 ok。未覆盖持续写入时快照或正式业务迁移。|
|会话|Axum 路由挂载 tower-sessions MemoryStore，Cookie 二次请求计数为 2，HttpOnly 和 SameSite=Strict 断言通过。该路由未编入原型服务。|
|嵌入资源|将 EXE 单独复制到含中文和空格的全新目录，移走 dist，启动后真实请求 /、/inventory、/index.html、JS、CSS、SVG，验证 HEAD、MIME、哈希资源缓存、缺失文件 404、未知 API JSON 404、静态 POST 405。Edge 刷新 /inventory 成功，测试限制页面只能请求本机同源。|
|Edge 159.0.4402.72|21 次检查后第 2 页 1 行，空筛选及清除、Enter 开启与 Escape 关闭弹窗、断开浏览器网络后显示连接失败、恢复后重试成功。断网前无页面错误或外部请求。见 [1280×720 浅色](p0-light.png)、[390×844 深色](p0-dark.png)。正常标签、表头、输入框、主按钮文字对比度分别为浅色 5.30、5.87、15.70、5.33，深色 8.53、6.76、12.22、7.60。仅抽测这四种。|
|托盘|主线程 Win32 消息循环获得 tray.rect，Tokio 后台响应 127.0.0.1:57483。测试读取实际菜单命令 ID 并向本进程托盘窗口发送 WM_COMMAND，收到匹配的 MenuEvent，服务优雅关闭、进程退出 0、端口拒绝连接。未用鼠标实际点开系统托盘。|
|审计|npm audit 退出 0。cargo-audit 0.23.0 以 cargo install cargo-audit --locked --root backend/target/audit 安装。默认公告库一度等待锁，另用官方 RustSec 浅克隆 b935532 运行 backend/target/audit/bin/cargo-audit audit --file backend/Cargo.lock --db backend/target/rustsec-db --no-fetch，退出 0。1691 条公告、233 个依赖，未报告已知漏洞。沙箱复查时 crates.io 索引锁警告，完整联网扫描也已结束，无漏洞报告。|

## 失败与修正

1. 首轮分页测试把页脚全文当作计数，出现翻页按钮后定位超时。改为匹配页脚内的计数，并断言下一页行数。
2. 浏览器发现 React Aria usePress 注入的 touch-action 规则被 CSP 阻止。仅为该固定样式增加精确 SHA-256，未放开任意内联样式。重新构建后复测通过。升级 React Aria 要复查。
3. 默认 MSVC 构建依赖 VCRUNTIME140.dll。候选参数 -StaticCrt 仅作用于本次指定目标的 release 构建。dumpbin /dependents /headers release/p0/StockFlow.exe 显示 8664 x64、Windows GUI，导入 kernel32、ws2_32、api-ms-win-core-synch-l1-2-0、user32、shell32、gdi32、msimg32、comctl32、ntdll、bcryptprimitives，未列出 VCRUNTIME140.dll 或 sqlite3.dll。未在干净机验证，未全局启用静态 CRT。

最终 EXE 为 6,314,496 字节，SHA-256 为 `FE9F645EF5B916211B276CA276D091860690FA987223F756241ACFEEB9DC7542`。release/p0 仅含此 EXE，产物和运行数据不进入 Git。

## 后续边界

[下一阶段计划](P1_PLAN.md) 涵盖正式配置、迁移、初始化、登录、持久会话、CSRF、RBAC 和 AppShell。未验收实际库存、Excel、正式备份恢复、单实例、自动浏览器、真实断网主机、非管理员干净机和两台 LAN 客户端。尚未完成全量可访问性、性能和发行许可证核查。
