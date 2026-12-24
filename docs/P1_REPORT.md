# StockFlow P1 基础框架开发报告

**代码已编写，尚未构建或验收。** 按用户要求，未执行 TypeScript 类型检查、lint、cargo check、Clippy、单元或集成测试、浏览器和托盘冒烟、打包。没有生成 P1 EXE 或 P1 截图。P0 的证据仅适用于之前的原型。

## 已写入的实现

|范围|入口与行为|
|---|---|
|配置与启动|[default.toml](../backend/default.toml)、[config.rs](../backend/src/config.rs)、[main.rs](../backend/src/main.rs)。从 EXE 目录定位，校验本地盘、数据目录锁、严格 TOML 和会话边界。首次创建 config.toml、data、logs。仅绑定 127.0.0.1，端口默认 8080。LAN 和计划备份配置为启用时拒绝启动。|
|数据库|[database.rs](../backend/src/database.rs)、[迁移](../backend/migrations)。stockflow.db 独立于 P0 探针库。旧库检查 integrity_check、foreign_key_check 及已知迁移前缀和校验和。升级先 VACUUM INTO、回读并计算 SHA-256。默认三角色、17 权限，不建默认账号。不自动删除或重建旧库。|
|初始化|[launcher.rs](../backend/src/launcher.rs)、[auth.rs](../backend/src/auth.rs)。128 位一次性码仅保存在进程内存中，通过本机托盘显示。初始化在取得写锁后复核空库，创建用户、关联 ADMIN、写审计后提交。重启未初始化的程序会重新生成码。|
|安全|[middleware.rs](../backend/src/middleware.rs)、[error.rs](../backend/src/error.rs)。检查连接的真实 peer、精确 Host 与写入 Origin，忽略转发地址。匿名 CSRF Cookie 有效期 600 秒，已登录请求使用绑定会话的令牌。写请求带 X-CSRF-Token。统一 JSON 响应、请求 ID、状态及耗时日志。HTTP 仅供本机，无 TLS。|
|认证|Argon2id、随机 salt、PHC、阻塞池最多两项并行。进程内每分钟同 IP 最多 40 次登录请求、同账号 8 次，包含成功请求。SQLite 保存会话 ID 和 CSRF 摘要。Cookie 为 HttpOnly、SameSite=Strict、Path=/，浏览器会话 Cookie。默认空闲 30 分钟、绝对 12 小时，5 分钟清理一次，授权时同时检查有效期。改密撤销旧会话并签发新会话。|
|授权|[access.rs](../backend/src/access.rs)、[路由](../backend/src/routes.rs)。服务端按当前角色权限并集判断，写事务中复核，拒绝越权授予及移除最后管理员。禁用、重置、调权与撤销同时清理会话。账号管理人员可只读查询角色以供分配，ADMIN 授予和移除仅限已有管理员。自定义角色维护页面及其授权确认在 P3 实施。|
|界面|[入口](../frontend/src/main.tsx)、[AppShell](../frontend/src/layouts/AppShell.tsx)、[认证表单](../frontend/src/features/auth/AuthForm.tsx)、[请求与缓存](../frontend/src/lib/api.ts)。未初始化时创建管理员，登录后默认个人账号，按权限显示只读账号/角色列表与服务检查。支持改密、临时密码强制改密、退出、主题和移动导航。业务工作台、库存及完整账号角色编辑页未进入本阶段。|

## 自测步骤

在根目录使用 PowerShell 7。以下命令供自测，本轮没有运行。

```powershell
./scripts/build.ps1 -StaticCrt
./scripts/smoke.ps1
```

1. [构建脚本](../scripts/build.ps1) 会先 npm ci，执行前后端检查及测试，再构建 release/p1/StockFlow.exe。不要用旧 release/p0 二进制或旧 dist 判断此次修改。
2. [冒烟脚本](../scripts/smoke.ps1) 会在 release 下创建独立测试目录，临时改名 dist，打开 Edge。看到创建管理员页面后，在 3 分钟内从本次测试托盘菜单查看本机初始化码，关闭提示框，在页面首栏输入 32 位码。脚本会填入随机测试密码，继续登录、改密、检查、退出。不要使用实际业务资料。测试目录会保留，浏览器截图仅在脚本运行时生成。
3. 手动运行构建后的 EXE 时打开 http://127.0.0.1:8080/ ，从托盘查看本次初始化码。全新目录需要单独初始化。首次成功后该码失效。日志在 logs/stockflow.log，启动失败时另查 EXE 旁 StockFlow.log。生产环境不得共享该目录。
4. 联调可在前端构建后使用 backend 下的 cargo run --locked -- --dev 和 frontend 下的 npm run dev。仅 debug 加 --dev 接受 Vite 的 127.0.0.1:5173，代理目标为 127.0.0.1:8080。使用该精确地址，不要换成 localhost。

## 验收清单（均待执行）

- [Rust 用例](../backend/src/p1_tests.rs) 覆盖从迁移 1 升级、连续打开、快照副本读取、未来版本拒绝、17/8/3 权限数量、并发 setup、转发头、Host/Origin、401/403、CSRF、最后管理员、强制改密、会话轮换、调权撤销和空闲过期。
- [浏览器用例](../frontend/tests/smoke.mjs) 依赖本机托盘和真实 Edge。另需人工核对焦点、窄屏、跨标签页失权、错误页和断连重试。
- 补验只读路径、损坏库、备份失败不迁移、进程重启、绝对过期、禁用/重置、限速、SQLite 忙锁和审计写入失败回滚。记录各命令退出码和脱敏日志，按目标设备校准 Argon2id 成本。
- 配置中的备份计划保留到 P4。升级快照不等同于完整备份管理和恢复工具。完整单实例、浏览器自动打开和 LAN 仍按 P5 验收。

## 工作区

原目录在 dev_leoxu 分支，没有首个提交。已配置 origin 为 [StockFlow](https://github.com/tuoziqiao/StockFlow.git)，查询时未返回远程分支。未提交、未推送。依赖版本与审计范围见 [依赖矩阵](DEPENDENCY_VALIDATION.md)。
