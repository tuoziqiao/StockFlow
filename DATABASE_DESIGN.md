# StockFlow — 数据库与库存一致性设计

版本 1.0｜SQLite + SQLx｜单仓库、整数库存｜此文为数据约束权威

## 1. 数据原则与字段规范

数据库位于主机本地 `data/stockflow.db`。绝不通过网络共享 SQLite 文件。所有数量用 INTEGER、非负值，单次交易 1..1,000,000,000，累计与余额限制 0..9,007,199,254,740,991（JS 安全整数范围）；超过拒绝。数据库 ID 也须在 JS 安全整数范围内，API 使用整数；使用 i64 checked_add/sub，不能浮点计算库存。日期业务字段用 YYYY-MM-DD；审计/创建时间统一 UTC RFC3339，按配置业务时区展示。空规格为非 NULL 空串，以确保唯一约束；所有输入修剪 Unicode 空白（包括全角空格），名称保留大小写展示；SKU 身份唯一采用规范化名称/规格的精确匹配，首版不做模糊合并。账号 login_key 将 ASCII 用户名 trim + lower，用户名仅 [a-zA-Z0-9_.-]、3–64 位，唯一。产品名称 1..100，规格 0..100，单位 1..20 字符（Rust 按字符校验），备注 ≤500。

实体关系：
```mermaid
erDiagram
 PRODUCTS ||--o{ PRODUCT_SKUS : contains
 PRODUCT_SKUS ||--|| INVENTORY_BALANCES : has
 PRODUCT_SKUS ||--o{ INVENTORY_TRANSACTIONS : records
 USERS ||--o{ INVENTORY_TRANSACTIONS : operates
 INVENTORY_TRANSACTIONS o|--o| INVENTORY_TRANSACTIONS : reverses
 USERS ||--o{ USER_ROLES : assigned
 ROLES ||--o{ USER_ROLES : grants
 ROLES ||--o{ ROLE_PERMISSIONS : includes
 PERMISSIONS ||--o{ ROLE_PERMISSIONS : defines
 USERS ||--o{ SESSIONS : authenticates
 USERS ||--o{ OPERATION_LOGS : audits
 USERS ||--o{ IDEMPOTENCY_KEYS : submits
 USERS ||--o{ IMPORT_BATCHES : imports
 IMPORT_BATCHES o|--o{ INVENTORY_TRANSACTIONS : groups
```

## 2. 数据表

下面为首个迁移的逻辑 DDL 基线；实际生成版本化 SQLx migrations 并执行测试。推荐 SQLite STRICT（使用 bundled SQLite 验证版本支持）；如不采用 STRICT，须添加 typeof(...) 检查防止非整数落库。created_at 等由服务端统一写入，不信任客户端。

```sql
CREATE TABLE users (
 id INTEGER PRIMARY KEY,
 login_key TEXT NOT NULL UNIQUE,
 username TEXT NOT NULL,
 display_name TEXT NOT NULL,
 password_hash TEXT NOT NULL,
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 must_change_password INTEGER NOT NULL DEFAULT 0 CHECK(must_change_password IN (0,1)),
 auth_version INTEGER NOT NULL DEFAULT 1,
 last_login_at TEXT,
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE roles (
 id INTEGER PRIMARY KEY,
 code TEXT NOT NULL UNIQUE,
 name TEXT NOT NULL UNIQUE,
 is_builtin INTEGER NOT NULL DEFAULT 0 CHECK(is_builtin IN (0,1)),
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL
) STRICT;
CREATE TABLE permissions (
 code TEXT PRIMARY KEY,
 name TEXT NOT NULL
) STRICT;
CREATE TABLE user_roles (
 user_id INTEGER NOT NULL REFERENCES users(id),
 role_id INTEGER NOT NULL REFERENCES roles(id),
 PRIMARY KEY(user_id, role_id)
) STRICT;
CREATE TABLE role_permissions (
 role_id INTEGER NOT NULL REFERENCES roles(id),
 permission_code TEXT NOT NULL REFERENCES permissions(code),
 PRIMARY KEY(role_id, permission_code)
) STRICT;
CREATE INDEX ix_user_roles_role ON user_roles(role_id);

-- 推荐自有 session store 的契约；若采用 tower-sessions，
-- 可使用其兼容迁移并保存等价字段或关联映射，必须验证可即时撤销。
CREATE TABLE sessions (
 id_hash TEXT PRIMARY KEY,
 user_id INTEGER NOT NULL REFERENCES users(id),
 auth_version INTEGER NOT NULL,
 csrf_hash TEXT NOT NULL,
 created_at TEXT NOT NULL,
 last_seen_at TEXT NOT NULL,
 expires_at TEXT NOT NULL,
 absolute_expires_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_sessions_user ON sessions(user_id);
CREATE INDEX ix_sessions_expiry ON sessions(expires_at);

CREATE TABLE app_meta (
 key TEXT PRIMARY KEY,
 value TEXT NOT NULL
) STRICT;

CREATE TABLE products (
 id INTEGER PRIMARY KEY,
 name TEXT NOT NULL UNIQUE CHECK(length(name) BETWEEN 1 AND 100),
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE product_skus (
 id INTEGER PRIMARY KEY,
 product_id INTEGER NOT NULL REFERENCES products(id),
 specification TEXT NOT NULL DEFAULT '' CHECK(length(specification)<=100),
 unit TEXT NOT NULL CHECK(length(unit) BETWEEN 1 AND 20),
 remark TEXT NOT NULL DEFAULT '' CHECK(length(remark)<=500),
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL,
 UNIQUE(product_id,specification)
) STRICT;

CREATE TABLE inventory_balances (
 sku_id INTEGER PRIMARY KEY REFERENCES product_skus(id),
 opening_stock INTEGER NOT NULL DEFAULT 0 CHECK(opening_stock BETWEEN 0 AND 9007199254740991),
 total_in INTEGER NOT NULL DEFAULT 0 CHECK(total_in BETWEEN 0 AND 9007199254740991),
 total_out INTEGER NOT NULL DEFAULT 0 CHECK(total_out BETWEEN 0 AND 9007199254740991),
 current_stock INTEGER NOT NULL DEFAULT 0 CHECK(current_stock BETWEEN 0 AND 9007199254740991),
 updated_at TEXT NOT NULL,
 CHECK(current_stock = opening_stock + total_in - total_out)
) STRICT;

CREATE TABLE import_batches (
 id INTEGER PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('opening','transactions')),
 file_sha256 TEXT NOT NULL,
 actor_id INTEGER NOT NULL REFERENCES users(id),
 row_count INTEGER NOT NULL CHECK(row_count>0),
 created_at TEXT NOT NULL,
 UNIQUE(kind,file_sha256)
) STRICT;

CREATE TABLE inventory_transactions (
 id INTEGER PRIMARY KEY,
 sku_id INTEGER NOT NULL REFERENCES product_skus(id),
 business_date TEXT NOT NULL,
 type TEXT NOT NULL CHECK(type IN ('IN','OUT')),
 quantity INTEGER NOT NULL CHECK(quantity BETWEEN 1 AND 1000000000),
 product_name_snapshot TEXT NOT NULL,
 specification_snapshot TEXT NOT NULL DEFAULT '',
 unit_snapshot TEXT NOT NULL,
 counterparty TEXT NOT NULL DEFAULT '' CHECK(length(counterparty)<=200),
 handler_name TEXT NOT NULL DEFAULT '' CHECK(length(handler_name)<=100),
 remark TEXT NOT NULL DEFAULT '' CHECK(length(remark)<=500),
 actor_id INTEGER NOT NULL REFERENCES users(id),
 balance_after INTEGER NOT NULL CHECK(balance_after BETWEEN 0 AND 9007199254740991),
 reverses_id INTEGER UNIQUE REFERENCES inventory_transactions(id),
 reversal_reason TEXT,
 import_batch_id INTEGER REFERENCES import_batches(id),
 import_row INTEGER,
 created_at TEXT NOT NULL,
 CHECK(reverses_id IS NULL OR reverses_id<>id),
 CHECK((reverses_id IS NULL AND reversal_reason IS NULL) OR
       (reverses_id IS NOT NULL AND length(trim(reversal_reason)) BETWEEN 1 AND 500
        AND reversal_reason IS NOT NULL)),
 CHECK((import_batch_id IS NULL AND import_row IS NULL) OR
       (import_batch_id IS NOT NULL AND import_row IS NOT NULL AND import_row>0)),
 UNIQUE(import_batch_id,import_row)
) STRICT;
CREATE INDEX ix_tx_sku_date ON inventory_transactions(sku_id,business_date DESC,id DESC);
CREATE INDEX ix_tx_date ON inventory_transactions(business_date DESC,id DESC);
CREATE INDEX ix_tx_type_date ON inventory_transactions(type,business_date DESC,id DESC);
CREATE INDEX ix_tx_actor ON inventory_transactions(actor_id);

CREATE TABLE operation_logs (
 id INTEGER PRIMARY KEY,
 actor_id INTEGER REFERENCES users(id),
 actor_name_snapshot TEXT,
 action TEXT NOT NULL,
 entity_type TEXT NOT NULL,
 entity_id TEXT,
 result TEXT NOT NULL CHECK(result IN ('SUCCESS','FAILURE')),
 summary_json TEXT NOT NULL,
 request_id TEXT,
 created_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_audit_time ON operation_logs(created_at DESC,id DESC);
CREATE INDEX ix_audit_actor_time ON operation_logs(actor_id,created_at DESC);

CREATE TABLE idempotency_keys (
 actor_id INTEGER NOT NULL REFERENCES users(id),
 scope TEXT NOT NULL,
 request_key TEXT NOT NULL,
 payload_sha256 TEXT NOT NULL,
 status_code INTEGER NOT NULL,
 response_json TEXT NOT NULL,
 created_at TEXT NOT NULL,
 PRIMARY KEY(actor_id,scope,request_key)
) STRICT;

-- 强化不可变约束：流水成功后只追加、不物理删除。
CREATE TRIGGER tx_no_update BEFORE UPDATE ON inventory_transactions
BEGIN SELECT RAISE(ABORT,'inventory transaction is immutable'); END;
CREATE TRIGGER tx_no_delete BEFORE DELETE ON inventory_transactions
BEGIN SELECT RAISE(ABORT,'inventory transaction is immutable'); END;
```

说明：
- products、product_skus、balances 在创建 SKU 时同一事务确保 balance 恰好一行。产品名、规格、单位已有流水不得更改；即使未来允许更名也必须保留快照。SKU/账号只停用不硬删；外键默认 RESTRICT/NO ACTION。
- 台账缓存 total_in/total_out/current_stock 与不可变流水必须一致。balance_after 是当次提交后真实余额，不是历史业务日期余额；回填历史按业务日期排序不应把 balance_after 当作历史时点余额。
- business_no 使用稳定 id 格式 TX-{id}，无需重复存储。原行是否已冲销用反向关联 EXISTS / LEFT JOIN 得到，不更新不可变原行。
- 会话清理可删除会话；用户密码不存在审计 JSON；账号登录/失败审计可单独事务记录，业务成功审计必须与业务同事务。日志与锁文件不混同数据库审计。
- import preview token 暂存可采用进程内有界缓存（绑定用户、文件 hash、expires、解析后的数据），服务重启后预检重新进行；不要持久化原始上传文件。批次表只有成功提交的记录。
- 预置 permission codes 从 PRD 逐一迁移种子化；角色 ADMIN、OPERATOR、VIEWER 使用稳定 code；ADMIN 的权限矩阵与新增权限迁移同步。首次启动不种子化管理员账户。
- 备份清单保存在 backups 目录的受控 manifest（ID、创建时间、schema version、大小、sha256、校验状态），设置文件不存密码。恢复审计在恢复后新事务追加，数据库本身可能回退审计，须另外保留本机恢复事件记录。
- 创建项校验：产品停用前确保所有 SKU 无余额并停用，SKU 启用需产品启用；普通交易和冲销都要求产品及 SKU 启用。

## 3. 原子事务

开启数据库后所有连接验证 foreign_keys=ON、busy_timeout=5000、synchronous=FULL；数据库 journal_mode=WAL。SQLx 连接池默认 4，按验证调整。每次业务写事务使用 BEGIN IMMEDIATE（版本 API 需验证）或事务内首条安全写操作先获取写锁，之后读取状态与授权，防止读快照升级冲突。不能在已有事务中再次 BEGIN。对忙锁有界处理、错误回滚，不吞异常。

### 3.1 入库

```sql
UPDATE inventory_balances
SET total_in = total_in + :qty,
    current_stock = current_stock + :qty,
    updated_at = :now
WHERE sku_id = :sku_id
  AND total_in <= 9007199254740991 - :qty
  AND current_stock <= 9007199254740991 - :qty;
```

### 3.2 出库（核心）

```sql
UPDATE inventory_balances
SET total_out = total_out + :qty,
    current_stock = current_stock - :qty,
    updated_at = :now
WHERE sku_id = :sku_id
  AND current_stock >= :qty
  AND total_out <= 9007199254740991 - :qty;
```

两类更新均须检查 rows_affected=1，否则区分 SKU 缺失、库存不足、累计溢出等；同事务读取新余额并插入 inventory_transactions（正数量、方向、快照、系统 actor、经办人、入库/出库所需权限）。追加 audit；保存幂等响应；commit 后才能返回成功。任一失败 rollback。不得用“当前库存直接赋值”替代增减。

### 3.3 幂等与冲销

1. 验证请求 key 格式，将规范化业务 payload（含目标 ID、方向、日期及所有业务字段）确定性序列化并 SHA-256；按 actor_id + scope + key 查历史响应。先检查当前会话及实际权限；同 payload 返回原结果，不同 payload 409。
2. 所有成功写入与 idempotency_keys 插入同事务；提交不确定时客户端复用同 key，避免重复流水。库存关键 key 不能按短 TTL 自动清理；导入额外唯一摘要。失败不保留可误判成功的记录。
3. 冲销读取原记录，确认 reverses_id IS NULL、没有任何反向记录（唯一约束保证），同 SKU、原数量、相反 type；冲销入库使用出库条件更新；冲销出库使用入库更新；日期当天，原因必填，系统操作人与经办人记录当前用户。另存 reversal_reason，关联原 ID。原行不改/不删。
4. 原始入库与冲销出库都算各自方向累计；原始出库与冲销入库也各自累计，余额相抵。原行和冲销行的审计均保留。

### 3.4 期初与导入

期初设置更新 opening_stock=current_stock，total_in/out 保持 0，仅在事务内确认 NOT EXISTS 流水并核对当前权限；同时写审计记录旧值/新值。禁止以直接更改期初来修复库存差错。产品期初导入只能创建新 SKU 或设置没有任何流水的已存在 SKU，并显式确认修改；键冲突、单位不一致时预检报错。历史导入先完成全文件验证，再开启一笔写事务；重新校验产品/期初存在、有效权限、每一行顺序的余额条件、文件摘要；插入 import_batches、所有事务流水及审计；错误整批回滚。使用测试时钟或不早于 2026-12-10 的业务当天，避免样例在过去的测试系统时钟被未来日期校验拒绝。

## 4. 台账查询和对账

```sql
SELECT p.name AS product_name, s.specification, s.unit,
       b.opening_stock, b.total_in, b.total_out, b.current_stock, s.remark
FROM inventory_balances b
JOIN product_skus s ON s.id=b.sku_id
JOIN products p ON p.id=s.product_id
ORDER BY p.name,s.specification,s.id;
```

查询仅参数化过滤，ESCAPE 处理 LIKE 特殊字符；不能将用户 sort 字符串直接拼入 SQL，映射允许列。对于汇总按单位 GROUP BY，避免混计；排序及分页稳定。业务台账默认全历史累计，流水日期过滤不改变其定义。

定期或管理员运行对账（只读）：
```sql
WITH totals AS (
 SELECT sku_id,
   SUM(CASE WHEN type='IN' THEN quantity ELSE 0 END) AS i,
   SUM(CASE WHEN type='OUT' THEN quantity ELSE 0 END) AS o
 FROM inventory_transactions GROUP BY sku_id
)
SELECT s.id
FROM product_skus s
LEFT JOIN inventory_balances b ON b.sku_id=s.id
LEFT JOIN totals t ON t.sku_id=s.id
WHERE b.sku_id IS NULL OR b.total_in<>COALESCE(t.i,0)
   OR b.total_out<>COALESCE(t.o,0)
   OR b.current_stock<>b.opening_stock+COALESCE(t.i,0)-COALESCE(t.o,0);
```
预期零行；如果发现异常，停止相关库存写入并提示本机管理员备份、排查，不能静默强制改余额。做 PRAGMA integrity_check、foreign_key_check 及业务对账，恢复后重跑。大量查询不可在长写事务中执行。

## 5. 迁移与测试

- migrations 按 SQLx 命名顺序（例如 0001_initial.sql、0002_seed_roles.sql），已发布迁移不可修改；新 schema 通过追加脚本。迁移编译嵌入，首次运行自动执行；旧库迁移前一致性备份，失败保持维护/退出，不继续服务或重建库。
- 对每个已支持的旧版本构建 fixture，测试升级与权限种子增量；检测比当前版本更新的库，拒绝旧程序启动；不默认降级 schema。
- 测试用临时文件 DB、隔离连接；迁移两次、外键约束、重复 SKU、负库存、超限、冲销关联、已用 SKU 禁改/期初锁、最后管理员、事务中途异常、50 次并发出库压力、幂等复用、批导入全回滚；用 PRD 的 13 行/9 SKU 精确比对 211+45−34=222。
- 在线备份用 SQLite Backup API 或 VACUUM INTO（版本和 SQLx 连接行为验证），不能只复制 .db；备份后校验完整性、对账及 SHA-256。恢复停服，见发布文档。

## 往来单位（0009）

`counterparties` 保存唯一单位名称（去除首尾空白后 1–200 字符，SQLite NOCASE）与启用状态。改名时同一事务将旧名称写入 `retired_counterparty_names`，用于过滤历史建议。普通出入库在同一事务内通过 `ON CONFLICT(name) DO NOTHING` 补建非空单位，仅实际新增时记录建档审计。流水仍保存名称文本，不回写历史记录。新增管理权限默认授予 ADMIN，原有权限触发器会撤销该角色用户的会话，升级后需重新登录。

## 流水往来单位更正（0010）

`transaction_counterparty_changes` 只追加，保存修改人 ID、显示名快照、时间、前后名称与可选原因。写事务内校验最新更正 ID 和冲销状态，补建缺失单位、追加更正与操作日志一起提交。原始流水和库存余额保持不变。`current_transactions` 以最新更正为准（包括空字符串），供列表、筛选、详情、历史建议和冲销取值。
