DROP TRIGGER admin_permission_no_delete;
CREATE TRIGGER admin_permission_no_delete BEFORE DELETE ON role_permissions
WHEN OLD.permission_code='role.manage'
 AND EXISTS(SELECT 1 FROM roles WHERE id=OLD.role_id AND code='ADMIN')
BEGIN SELECT RAISE(ABORT,'protected administrator role management'); END;
