-- Customer 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-customer', NULL, 'Customer', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-customer-main', 'menu-customer', 'Customer管理', 'C', '/customer', 'customer:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-customer-create', 'menu-customer-main', '新建', 'F', NULL, 'customer:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-customer-update', 'menu-customer-main', '编辑', 'F', NULL, 'customer:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-customer-delete', 'menu-customer-main', '删除', 'F', NULL, 'customer:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/customers，前端页面路径是 /customer（按需改名）。
