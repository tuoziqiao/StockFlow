# StockFlow — Codex 工程执行规范

版本：1.0（开发基线）｜语言：简体中文｜目标：Windows x64 单 EXE 局域网小型仓库管理系统

## 1. 项目目标与强制边界

将 StockFlow 开发为单仓库、少量并发用户使用的离线可用 Web 管理系统。双击 `StockFlow.exe` 即启动服务、显示托盘图标并打开本机浏览器；同一局域网其他设备经主机 IP 登录，共享主机 SQLite 数据。程序必须能在没有 Node.js、Rust、数据库服务器及外部 CDN 的目标 Windows 机器上运行。

强制技术栈：
- React + TypeScript + Vite + HeroUI + Tailwind CSS + TanStack Table；macOS + Linear 启发的独立视觉体系。
- Rust + Axum + Tokio + SQLx SQLite + rust-embed + tray-icon；Windows x64 MSVC 发布。
- Session Cookie、服务端 RBAC、Argon2id、原子库存事务、冲销、Excel 导入导出、数据库备份与迁移。
- 不得引入 ASP.NET、Electron、Tauri、Docker、Nginx；不使用微服务、Redis、外置数据库服务。不得擅自换掉规定技术栈或引入收费 UI 组件。额外依赖须说明理由、许可、版本、体积影响。

## 2. 文档阅读顺序与权威范围

1. 本文件：开发流程、质量门槛、不可违反约束。
2. [PRODUCT_REQUIREMENTS.md](PRODUCT_REQUIREMENTS.md)：业务范围、功能、权限、真实测试数据。
3. [TECHNICAL_ARCHITECTURE.md](TECHNICAL_ARCHITECTURE.md)：模块、HTTP API、安全、并发。
4. [DATABASE_DESIGN.md](DATABASE_DESIGN.md)：数据模型、事务、迁移、对账。
5. [UI_DESIGN_SYSTEM.md](UI_DESIGN_SYSTEM.md)：页面、交互、组件与可访问性。
6. [BUILD_AND_DEPLOYMENT.md](BUILD_AND_DEPLOYMENT.md)：构建、单 EXE、局域网、备份、升级。

同一规则冲突时，以该规则所属权威文档为准；若仍冲突，记录并请求澄清，不擅自改变库存或安全规则。先读仓库现有代码、配置、测试与 Git 状态；保护用户已有改动，不重置或覆盖无关文件。不要提交真实密码、生产库、日志或个人业务资料到 Git。

## 3. 推荐目录

```text
StockFlow/
  AGENTS.md
  PRODUCT_REQUIREMENTS.md
  TECHNICAL_ARCHITECTURE.md
  UI_DESIGN_SYSTEM.md
  DATABASE_DESIGN.md
  BUILD_AND_DEPLOYMENT.md
  frontend/
    package.json
    package-lock.json
    src/
      app/             # 路由、providers、权限路由
      components/      # 通用业务组件
      layouts/
      features/{dashboard,inventory,transactions,products,users,roles,audit,settings,auth}/
      lib/             # http、格式化、校验、类型
      styles/
    tests/
  backend/
    Cargo.toml
    Cargo.lock
    build.rs
    migrations/
    src/
      main.rs
      app.rs
      config.rs
      error.rs
      state.rs
      database/
      middleware/
      modules/{auth,inventory,transactions,products,users,roles,audit,settings}/
      assets/
      excel/
      backup/
      launcher/
    tests/
  scripts/{dev.ps1,build.ps1,release.ps1}
  docs/                 # 依赖验证、发布及测试结果
  release/              # 构建产物（忽略）
```

可根据现有仓库调整物理目录，但保持模块职责；优先一个 Cargo package，不为了分层增加大量 crate。业务逻辑不能塞进 HTTP handler，数据库访问不能散落在 UI；避免过度抽象。

## 4. 分阶段执行（每阶段完成后测试）

| 阶段 | 实施任务 | 通过门槛 |
|---|---|---|
| P0 环境与依赖 | 检查 Git、锁文件、官方文档、MSVC、依赖兼容矩阵；搭建最小 React + HeroUI 表格与 Axum + SQLx + 内嵌资源 PoC | 类型检查、构建、数据库启动、Windows 托盘 PoC 有实际证据；无法验证则标为阻塞 |
| P1 基础框架 | 配置、数据目录、迁移、错误响应、前端 AppShell、登录/本机初始化、Session、RBAC | 非授权 API 401/403；首次初始化不可被远端抢占 |
| P2 产品与库存 | SKU、期初、台账查询、出入库、幂等、并发出库、审计 | 样例全部对账；并发与回滚测试通过 |
| P3 业务界面 | 台账、流水、工作台、账号角色、产品管理、冲销、筛选分页 | 每个核心操作可在浏览器完成；权限和错误状态完整 |
| P4 Excel 与维护 | 模板、预检、事务导入、导出、自动/手动备份、审计、恢复工具 | 重复导入与错误行测试、活跃库一致性备份、恢复演练通过 |
| P5 发布 | rust-embed release、单实例、托盘、浏览器启动、局域网、升级迁移、故障提示 | 干净 Windows x64 环境单 EXE 运行；两台物理/虚拟局域网客户端验收 |
| P6 交付 | 回归测试、文档、依赖许可证、校验和、问题清单 | 所有强制验收项通过；未通过的不得宣称完成 |

每阶段先列实施清单、修改范围、风险和测试；执行后汇报文件、命令、结果和遗留事项。不要以静态 mock 代替真实接口。允许测试 fixture，不允许在正式版自动导入样例或默认管理员密码。开发环境可重建测试数据库，但生产数据不得自动清空。

## 5. 编码规范

- Rust：cargo fmt、clippy；生产路径不盲目 unwrap/expect；统一错误映射、结构化 tracing；所有 SQL 参数绑定，动态排序白名单。公共服务方法注明关键不变量。
- TypeScript：strict；拒绝随意 any、忽略 TS 错误；组件拆分合理；使用稳定 row ID；统一 API 错误和查询缓存失效策略。
- 验证以服务端为准。时间、数量、ID、权限和库存不能信任浏览器传入值。不要在客户端直接访问 SQLite。
- 业务写入事务化，流水只追加，冲销不删除原记录；审计与业务操作同一事务；出库库存限制使用数据库条件更新，禁止只靠先读后写。
- 静态资源包含字体（若使用）、图标、JS/CSS；生产无跨域、无互联网依赖。避免在日志输出 Cookie、密码、CSRF token 或完整敏感请求体。
- 保持模块内测试；对关键业务使用真正 SQLite 临时文件测试并发，不能只依赖 mock/内存数据库。
- 首次页面不出现虚假数据、不虚构占位功能；所有可见按钮必须有行为或明确禁用原因。

## 6. 依赖兼容与验证

不凭印象锁定版本。实施时查阅各项目官方文档、发布说明、许可证；验证 React/HeroUI/Tailwind/Vite/TS 的 peer dependencies，TanStack Table 与 React 适配，Axum/Tokio/Tower/Session/SQLx 的版本和 feature 相容，rust-embed release 与 tray-icon Windows 消息循环、MSVC runtime 与 SQLite 链接方式。将实际版本、链接、测试命令、结果、已知限制写入 `docs/DEPENDENCY_VALIDATION.md`，保留 package-lock.json 和 Cargo.lock；禁止为了通过安装使用 --force / --legacy-peer-deps 或关闭安全检查。安全漏洞审计结果须处理或记录风险与接受决定。

## 7. 最低持续集成与交付门槛

- 前端：`npm ci`、lint、typecheck、单元/组件测试、`npm run build`；浏览器 E2E 覆盖登录、产品、出入库、库存、权限与失败路径。
- 后端：`cargo fmt --check`、`cargo clippy --all-targets --all-features -- -D warnings`（若 feature 不互斥；否则按正式组合）、`cargo test --locked`；集成测试包含真实迁移和 SQLite 并发。
- 发行：按部署文档执行 PowerShell release；校验 EXE、静态资源回退、API 404、进程退出、端口冲突、断网、非管理员用户、局域网、防火墙、备份及升级。
- 不能在非 Windows 环境测试托盘与 EXE 时，明确写出未验证项，不能将 Linux 构建替代 Windows 发布验收。
- 验收证据保存命令、退出码、日志/截图（脱敏）与版本。修复失败，或如实报告阻塞。任何迁移必须验证旧库数据保留和备份恢复。

## 8. 完工定义

需求文档的全部 P0/P1 必须项通过、测试可重跑、锁文件完整、构建脚本一键化、发布包为单 EXE（运行后数据目录独立生成）、用户能独立部署并升级。提交小而可审查的改动，最终说明实际完成内容、测试、未测项、重要取舍。
