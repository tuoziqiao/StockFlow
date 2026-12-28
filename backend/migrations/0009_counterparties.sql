CREATE TABLE counterparties (
 id INTEGER PRIMARY KEY,
 name TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK(length(trim(name)) BETWEEN 1 AND 200),
 is_active INTEGER NOT NULL CHECK(is_active IN (0,1))
) STRICT;

-- 更名前的名称不再通过历史流水自动推荐。
CREATE TABLE retired_counterparty_names (
 name TEXT PRIMARY KEY COLLATE NOCASE
) STRICT;

INSERT INTO permissions(code,name) VALUES ('counterparty.manage','管理往来单位');
INSERT INTO role_permissions(role_id,permission_code)
 SELECT id,'counterparty.manage' FROM roles WHERE code='ADMIN';
