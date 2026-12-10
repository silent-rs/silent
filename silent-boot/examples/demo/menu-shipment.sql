-- Shipment 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-shipment', NULL, 'Shipment', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-shipment-main', 'menu-shipment', 'Shipment管理', 'C', '/shipment', 'shipment:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-shipment-create', 'menu-shipment-main', '新建', 'F', NULL, 'shipment:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-shipment-update', 'menu-shipment-main', '编辑', 'F', NULL, 'shipment:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-shipment-delete', 'menu-shipment-main', '删除', 'F', NULL, 'shipment:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/shipments，前端页面路径是 /shipment（按需改名）。
