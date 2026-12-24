INSERT INTO roles(code,name,is_builtin,created_at,updated_at) VALUES
 ('ADMIN','管理员',1,strftime('%Y-%m-%dT%H:%M:%SZ','now'),strftime('%Y-%m-%dT%H:%M:%SZ','now')),
 ('OPERATOR','仓库员',1,strftime('%Y-%m-%dT%H:%M:%SZ','now'),strftime('%Y-%m-%dT%H:%M:%SZ','now')),
 ('VIEWER','只读用户',1,strftime('%Y-%m-%dT%H:%M:%SZ','now'),strftime('%Y-%m-%dT%H:%M:%SZ','now'));
INSERT INTO permissions(code,name) VALUES
 ('dashboard.read','查看工作台'),('inventory.read','查看库存'),('transaction.read','查看流水'),
 ('transaction.in','入库'),('transaction.out','出库'),('transaction.reverse','冲销'),
 ('inventory.export','导出库存'),('transaction.export','导出流水'),
 ('product.read','查看产品'),('product.manage','管理产品'),('inventory.opening','设置期初'),
 ('import.manage','导入'),('user.manage','管理账号'),('role.manage','管理角色'),
 ('audit.read','查看日志'),('backup.manage','管理备份'),('settings.read','查看设置');
INSERT INTO role_permissions(role_id,permission_code)
 SELECT r.id,p.code FROM roles r CROSS JOIN permissions p
 WHERE r.code='ADMIN'
 OR (r.code IN ('VIEWER','OPERATOR') AND p.code IN ('dashboard.read','inventory.read','transaction.read'))
 OR (r.code='OPERATOR' AND p.code IN ('transaction.in','transaction.out','inventory.export','transaction.export','product.read'));
CREATE INDEX ix_sessions_absolute ON sessions(absolute_expires_at);
CREATE TRIGGER protect_admin BEFORE DELETE ON roles WHEN OLD.code='ADMIN'
 BEGIN SELECT RAISE(ABORT,'protected administrator'); END;
CREATE TRIGGER protect_admin_identity BEFORE UPDATE ON roles WHEN OLD.code='ADMIN'
 BEGIN SELECT RAISE(ABORT,'protected administrator'); END;
