-- Warehouse 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-warehouse', NULL, 'Warehouse', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-warehouse-main', 'menu-warehouse', 'Warehouse管理', 'C', '/warehouse', 'warehouse:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-warehouse-create', 'menu-warehouse-main', '新建', 'F', NULL, 'warehouse:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-warehouse-update', 'menu-warehouse-main', '编辑', 'F', NULL, 'warehouse:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-warehouse-delete', 'menu-warehouse-main', '删除', 'F', NULL, 'warehouse:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/warehouses，前端页面路径是 /warehouse（按需改名）。
