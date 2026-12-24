CREATE TABLE users (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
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
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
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

CREATE TABLE operation_logs (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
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
