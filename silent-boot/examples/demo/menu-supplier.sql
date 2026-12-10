-- Supplier 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-supplier', NULL, 'Supplier', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-supplier-main', 'menu-supplier', 'Supplier管理', 'C', '/supplier', 'supplier:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-supplier-create', 'menu-supplier-main', '新建', 'F', NULL, 'supplier:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-supplier-update', 'menu-supplier-main', '编辑', 'F', NULL, 'supplier:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-supplier-delete', 'menu-supplier-main', '删除', 'F', NULL, 'supplier:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/suppliers，前端页面路径是 /supplier（按需改名）。
