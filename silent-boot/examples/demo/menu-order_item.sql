-- OrderItem 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-order_item', NULL, 'OrderItem', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-order_item-main', 'menu-order_item', 'OrderItem管理', 'C', '/order_item', 'order_item:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-order_item-create', 'menu-order_item-main', '新建', 'F', NULL, 'order_item:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-order_item-update', 'menu-order_item-main', '编辑', 'F', NULL, 'order_item:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-order_item-delete', 'menu-order_item-main', '删除', 'F', NULL, 'order_item:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/order_items，前端页面路径是 /order_item（按需改名）。
