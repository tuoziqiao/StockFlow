-- 管理员权限只能在版本化迁移中扩充，禁止移除或改写。
CREATE TRIGGER admin_permission_no_delete BEFORE DELETE ON role_permissions
WHEN EXISTS(SELECT 1 FROM roles WHERE id=OLD.role_id AND code='ADMIN')
BEGIN SELECT RAISE(ABORT,'protected administrator permission'); END;

CREATE TRIGGER permission_replace_only BEFORE UPDATE ON role_permissions
BEGIN SELECT RAISE(ABORT,'replace role permissions via delete and insert'); END;

-- 未来角色维护服务在同一事务内写审计。权限增减立即使现有 Cookie 失效。
CREATE TRIGGER permission_granted AFTER INSERT ON role_permissions
BEGIN
 UPDATE users SET auth_version=auth_version+1
 WHERE id IN (SELECT user_id FROM user_roles WHERE role_id=NEW.role_id);
 DELETE FROM sessions WHERE user_id IN (SELECT user_id FROM user_roles WHERE role_id=NEW.role_id);
END;
CREATE TRIGGER permission_revoked AFTER DELETE ON role_permissions
BEGIN
 UPDATE users SET auth_version=auth_version+1
 WHERE id IN (SELECT user_id FROM user_roles WHERE role_id=OLD.role_id);
 DELETE FROM sessions WHERE user_id IN (SELECT user_id FROM user_roles WHERE role_id=OLD.role_id);
END;
