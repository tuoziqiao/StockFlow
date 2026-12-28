# StockFlow — 技术架构

版本 1.0｜模块化单体｜参阅 PRD、DATABASE_DESIGN 与 BUILD_AND_DEPLOYMENT

## 1. 架构和技术选型

```mermaid
flowchart LR
  A[本机浏览器] --> C[StockFlow.exe]
  B[局域网浏览器] --> C
  subgraph C[Windows 单 EXE]
    D[Axum HTTP / 静态资源]
    E[Session / CSRF / RBAC]
    F[业务服务]
    G[SQLx]
    H[React 构建产物 rust-embed]
    T[tray-icon Windows 主线程]
    D --> H
    D --> E --> F --> G
    T --> D
  end
  G --> I[(主机 SQLite)]
  G --> J[备份]
```

前后端开发阶段独立，发布同源；所有 API 同一主机、相对路径，生产不启用宽松 CORS。浏览器不接触数据库。主机为唯一写入服务，单进程、禁止将 DB 置于 SMB / NAS / 云盘同步目录。断互联网可以用，主机关机或休眠不能用。

| 层 | 强制 / 建议 | 职责 |
|---|---|---|
| UI | React、TypeScript、Vite、HeroUI、Tailwind CSS、TanStack Table（强制） | 组件、数据表格、编译打包 |
| 其余前端 | React Router、TanStack Query、React Hook Form + Zod、Lucide React、Recharts（建议） | 路由、缓存、表单、图标、图表 |
| HTTP | Axum、Tokio（强制）、Tower/Tower HTTP（建议） | API、异步服务、中间件 |
| 数据 | SQLx SQLite（强制） | 迁移、事务、连接池 |
| 静态资源 | rust-embed（强制），mime_guess（建议） | 从 Vite dist 嵌入 release 二进制 |
| 会话 | Session Cookie（强制），tower-sessions 或经验证的等价服务端实现 | SQLite 持久化会话 |
| 认证 | Argon2id（密码哈希）、OS CSPRNG（建议 argon2、rand/getrandom） | 密码与随机令牌 |
| Excel | Calamine + rust_xlsxwriter（建议，验证读取限制与许可证） | xlsx 导入/导出 |
| 日志 | tracing + tracing-subscriber（建议） | 结构化脱敏日志和滚动 |
| Windows | tray-icon（强制），合适的 Windows 事件循环 / webbrowser / local-ip-address / windows-sys（建议） | 托盘、默认浏览器、局域网地址、互斥 |
| 配置 | serde、toml（建议） | 配置文件 |
| 可选 HTTPS | rustls + Axum 兼容 HTTPS 适配层（需验证） | 对不可信局域网启用 TLS |

实际版本由 P0 兼容性验证确定并锁定，禁止未经验证声称某个组合可用。不得依赖外部 CDN、远程身份服务、收费 HeroUI Pro 组件；不使用 ASP.NET、Electron、Tauri、Docker、Nginx。

## 2. 模块与职责

- app/state/config/error：组装 Router、AppState（连接池、配置、服务句柄）、配置校验、统一错误和 request_id。
- database：连接配置、迁移、事务辅助与健康检查。
- middleware：session、登录/CSRF、权限、请求限额、安全响应头、request-id、超时。
- modules/auth：首次初始化、登录、退出、改密、会话清理。
- modules/products：产品、规格、单位、停启、期初；禁改已被流水引用身份。
- modules/inventory：台账、库存汇总、对账；库存变更只能经 transaction service 或期初服务。
- modules/transactions：参数规范化、幂等、入出库、冲销、原子审计。
- modules/users、roles：身份、授权与最后管理员保护；禁止权限提升绕过。
- modules/audit、settings：审计检索和受限设置视图。
- excel：解析限额、模板、预检、确认；调用业务事务服务，不直接覆盖余额。
- backup：数据库一致性快照、保留、验证、离线恢复。
- assets：静态资源、MIME、缓存、SPA fallback。
- launcher：单实例、Windows 托盘消息循环、本机浏览器、网络地址、graceful shutdown。

典型模块：routes/handler → service → repository / SQLx。service 持有事务范围，repository 接收同一事务句柄，不得内部另开连接提交。业务层返回领域错误，HTTP 统一转换。库存和权限不变量必须由服务端数据库事务保护。

## 3. HTTP API v1 契约

基础路径 /api/v1；除健康探针/初始化状态/登录外均需会话；所有写操作（包括登录、初始化、退出）需要 Origin 校验，已认证写操作额外 CSRF。登录前必要的 CSRF 可由短期匿名会话提供。下表省略共同前缀。

| 方法 | 路径 | 权限 / 用途 |
|---|---|---|
| GET | /health | 匿名，仅返回健康状态，不泄漏路径/版本/内部信息 |
| GET | /setup/status | 匿名，仅返回 initialized |
| POST | /setup | 未初始化 + 真实 loopback 地址 + 本机一次性 token |
| GET | /auth/csrf | 匿名/已登录会话获取 token，no-store |
| POST | /auth/login | 匿名 + 登录限速，轮换 session |
| GET | /auth/me | 会话，当前用户/权限/CSRF |
| POST | /auth/logout, /auth/password | 当前用户，撤销/轮换会话 |
| GET | /dashboard | dashboard.read |
| GET | /inventory | inventory.read |
| GET | /inventory/{sku_id} | inventory.read |
| GET | /inventory/export | inventory.export |
| GET | /transactions | transaction.read，可选 reversal_status 为 unreversed（未冲销原单）、reversed（已冲销原单）或 reversal（冲销流水），省略时查询全部 |
| GET | /transactions/specifications | transaction.read，按产品名称和规格选择已有流水的 SKU，包含已停用规格 |
| GET | /transactions/{id} | transaction.read |
| POST | /transactions | transaction.in 或 transaction.out（按 type） |
| POST | /transactions/{id}/reverse | transaction.reverse |
| GET | /transactions/export | transaction.export |
| GET | /products, /products/{id}/skus | product.read |
| PATCH | /transactions/{id}/counterparty | transaction.read 及对应方向登记权限。提交 counterparty、change_id（详情 counterparty_changes 首条 id，无历史传 0）、可选 reason。过期版本或已冲销返回 409 |
| GET/POST/PATCH | /counterparties, /counterparties/{id} | counterparty.manage，列表、新增、编辑名称与启用状态。正常出入库可凭对应登记权限自动补建缺失单位，不能修改已有单位 |
| POST/PATCH | /products, /products/{id} | product.manage；PATCH 不变更已使用 SKU 对应身份 |
| POST/PATCH | /products/{id}/skus, /skus/{id} | product.manage |
| PUT | /skus/{id}/opening | inventory.opening，首条流水前 |
| GET/POST/PATCH | /users, /users/{id} | user.manage |
| PUT | /users/{id}/roles | user.manage；可授予哪些角色需严格检查 |
| POST | /users/{id}/reset-password, /users/{id}/revoke-sessions | user.manage |
| GET | /roles, /permissions | role.manage；账号分配读取角色列表允许 user.manage（只读） |
| POST/PATCH/DELETE | /roles, /roles/{id} | role.manage；仅管理员可写，预置角色仅允许修改权限，ADMIN 必须保留 role.manage，已分配自定义角色不得直接删除 |
| PUT | /roles/{id}/permissions | role.manage |
| GET | /audit | audit.read |
| GET | /imports/{kind}/template | import.manage；kind=opening 或 transactions |
| POST | /imports/{kind}/preview | import.manage，multipart |
| POST | /imports/{kind}/commit | import.manage，预检 token + 幂等 key |
| GET/POST | /backups | backup.manage；列表/手动备份 |
| GET | /backups/{id}/download | backup.manage；敏感 DB 文件，仅在 TLS 或本机访问，审计 |
| GET | /settings | settings.read，脱敏服务配置；网络配置本机编辑 |

路由注册时静态 export 等路径优先匹配；/api 下未知路径独立返回 JSON 404，绝不回退 SPA。

### 请求响应

```json
{
  "business_date": "2026-12-10",
  "type": "OUT",
  "sku_id": 5,
  "quantity": 5,
  "counterparty": "独立站发货",
  "handler_name": "黄观锦",
  "remark": ""
}
```

手工入库请求省略 `handler_name`，服务端忽略传入值并记录当前账号展示名。手工出库仍须提交该字段。

POST /transactions 和 reverse/commit 请求头 `Idempotency-Key` 为 UUID（每个逻辑操作唯一）；同一个操作重试复用 key，修改业务数据必须新 key。客户端不能提供 actor_id、余额变化或管理员标识。返回 HTTP 201（重放返回原成功结果和原状态码）：
```json
{"data":{"id":42,"business_no":"TX-42","quantity":5,"current_stock":65},"request_id":"..."}
```
current_stock 是当次提交后余额快照，重放不会重新扣减，前端 invalidate 台账取得最新值。

统一列表：GET /inventory?page=1&page_size=20&q=3D01&sort=current_stock&order=desc；page_size 默认 20，上限 100；过滤和排序白名单，排序并列以 id 保证稳定。流水另支持 from/to（业务日期包含边界）、type、sku_id、counterparty、handler_name。返回 data.items、page、page_size、total、request_id。数量整数、ID 使用安全范围内数字（限制至 JS safe integer 或全局改十进制字符串），日期 YYYY-MM-DD，UTC 时间 RFC3339。所有 API 文本 UTF-8。导出应用相同过滤排序，不受分页限制但有导出上限，并明确超限提示。

错误形状：
```json
{"error":{"code":"INSUFFICIENT_STOCK","message":"库存不足","details":{"available":2}},"request_id":"..."}
```
400 请求不能解析；401 未登录；403 权限/CSRF 不满足；404 不存在；409 库存不足、重复冲销、幂等冲突、期初锁定；422 字段或业务输入错误（含字段路径）；413 上传过大；429 限速；503 DB 繁忙/维护可重试（带 Retry-After）；500 通用异常。日志记录详细内部错误但不向浏览器返回 SQL、栈或绝对路径。

## 4. 身份与安全模型

- 目标仅可信专用局域网。HTTP 是便携模式的兼容选项，会明文传输凭证和业务数据；首次启用 LAN 必须显示该风险并明确确认。共享/不可信局域网必须启用 HTTPS 或受控加密网络；不得自动映射公网端口、关闭防火墙或开放公共网络规则。
- 首次启动只监听 127.0.0.1；生成高熵一次性 token，交给本机受控初始化界面（避免 URL 查询串、日志与 Referrer），初始化与创建管理员为一次事务。真实 peer 地址判断 loopback，不信任 X-Forwarded-For；接口配置允许 host/origin 校验。初始化成功失效 token，再经本机确认启用 LAN 并重新绑定。
- 密码使用 Argon2id + 独立随机 salt 和 PHC 字符串；成本以目标设备基准测试，校准且不能随意降级；长度建议 6..128 字符，无固定默认密码、不存明文、重置临时密码首次登录强制改密。登录失败使用相同错误描述；限制按 IP + 账号，避免账号枚举；密码哈希放阻塞任务池并限制并发。
- 高熵不可预测 session ID，Cookie HttpOnly、SameSite=Strict、Path=/、不设置 Domain；TLS 下 Secure 强制，HTTP 模式不得伪称有传输加密。Cookie 值不放 localStorage；服务端 SQLite 存储，可优先存 session ID 的摘要。登录/改密轮换；空闲 30 分钟、绝对 12 小时（可配置）；定期清除过期会话。
- 双重 CSRF 防线：每次状态变更校验精确 Origin/Host（非可信 origin 拒绝；缺失默认拒绝），会话绑定的 CSRF token 放 X-CSRF-Token，常量时间校验。启用 DNS rebinding 防护：仅允许已配置本机/局域网 Host 与端口，适配多网卡时由管理员确认；拒绝跨站认证请求。禁止生产任意 CORS，开发 Vite proxy 同源。
- 服务端按当前 RBAC 判定权限，写入在事务中再次核对操作用户和权限版本，避免撤权竞态。角色权限/账号调整、最后管理员校验、会话撤销原子化。用户/角色管理权限可涉及提权：除管理员恢复 ADMIN 自身权限外，只有当前授权能力允许的范围可授予，管理员预置角色的授予/移除只允许现有管理员；禁止普通账号为自己扩大权限。
- CSP（仅同源资源；HeroUI 样式所需例外必须最小化验证）、X-Content-Type-Options: nosniff、frame-ancestors 'none'、Referrer-Policy: no-referrer。拒绝上传任意路径，备份下载按服务端 ID 解析，禁止 path traversal。文件 IO、Excel 解析与重任务使用受限 spawn_blocking 并设置体积、并发、时间预算。
- 所有带认证数据响应 no-store。静态文件按哈希资源缓存；日志不含密钥、用户名以外的敏感字段，不记录完整表单。审计保存业务必要信息。

## 5. 库存事务、并发与一致性

详细 SQL 与约束见数据库文档。每个写操作在单一 SQLx 事务执行：幂等检查/保留写锁→再校验用户与 SKU、数量、期初状态→条件更新余额→追加流水→追加审计→保存幂等结果→commit。失败全部回滚。禁止先查询余额然后在独立事务中扣减。

SQLite WAL、foreign_keys=ON、busy_timeout 5000、synchronous=FULL（每连接设置并验证），建议连接池 4~8、写事务短小；在事务前完成 Excel 解析、密码哈希等慢工作。写事务使用经验证的 BEGIN IMMEDIATE 或第一条可靠写操作获得写锁，不能在一个已开启事务再 BEGIN。遇 SQLITE_BUSY 做有界重试/503，不无限等待；重用幂等 ID。前端不乐观修改余额，只在提交成功后 invalidate 查询。

## 6. 生产嵌入式前端

Vite build 生成 dist，base=/，确保本地资源引用。RustEmbed 指向 frontend/dist（相对 backend/Cargo.toml 或经验证的编译路径），正式构建必须在 dist 已生成且非空时进行，确保 release 将内容嵌入，而非磁盘读取；若开发模式读文件，不能将开发二进制发布。
- GET/HEAD / 及合法 SPA 路由（例如 /inventory、/transactions）返回 index.html。
- /assets/ 及其他显式静态文件按资源路径准确匹配；不存在返回 404，不以 HTML 冒充 JS/CSS。
- index.html no-cache 或 no-store；带内容 hash 的资源 Cache-Control public,max-age=31536000,immutable；MIME 正确。
- 拒绝不安全路径、非 GET/HEAD 静态请求。禁止 API fallback HTML。
- 生产无 Node 服务、无反向代理。Vite dev proxy /api → 本机 Axum，避免硬编码 localhost 生产 API。

## 7. 前端数据流

Query client 管理远端状态，表格查询条件存 URL；仅主题/折叠等本地 UI 状态用 Context 或 Zustand，认证权限源自 /auth/me。请求封装 credentials:same-origin、CSRF、JSON 错误；401 清除缓存并跳转登录；403 显示无权；503 可重试；写操作不自动生成新 key 重试。表格服务端分页、筛选和排序；提交后刷新所有受影响 query keys（台账、流水、工作台）。权限变化清理旧缓存。表单以 Zod 提前校验，但 Rust 必须重复验证。

## 8. 进程生命周期与配置

启动顺序：单实例互斥→确定 EXE 所在路径与数据目录→检查可写→读取配置→检测数据库状态→迁移前备份（有旧库且版本变化时）→打开 DB→启动 Axum listener→等待 health→托盘→自动浏览器。tray-icon 运行在 Windows 主线程消息循环中，Tokio 运行时管理后台 server；消息传递通过 channel，不能阻塞 UI。退出时停止接收请求、等待活动请求（有界）、关闭连接池和 flush 日志；不强杀进程。第二次启动打开既有健康本机页面而不是另起写服务。端口冲突提示改配置，不杀其他进程。

配置例（实际 schema 由 serde 严格解析）：
```toml
[server]
port = 8080
lan_enabled = false
allowed_hosts = []
timezone = "Asia/Shanghai"
[session]
idle_minutes = 30
absolute_hours = 12
[backup]
enabled = true
daily_time = "02:00"
retention_count = 14
```
LAN 启用后监听 0.0.0.0:端口；配置需仅本机修改，安全模式不因端口冲突静默改变。自动打开 http://127.0.0.1:port 或启用 TLS 后的正确 URL；局域网提供真实选定网卡 IPv4，不假定 IP。备份、升级、恢复详见部署文档。主机睡眠错过计划备份时，下次启动补一次。

## 9. 测试与可观测性

Rust 单元（验证、错误、权限）+ 临时磁盘 SQLite 集成（迁移、事务、并发、幂等、回滚、对账）+ Axum HTTP Router 集成（cookie、CSRF、未授权、静态 MIME、导入限额）。前端单元验证格式和权限、组件测试表格及 dialog、Playwright 等 E2E 使用真实后端（动态端口、临时库）。故障注入：写流水/审计失败、端口占用、损坏库、只读路径、断网、重复启动。日志含 request_id、耗时、状态、错误码，审计与运行日志独立。验收指标见 PRD；Windows 干净机与真实 LAN 为发布硬门槛。
