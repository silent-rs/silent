-- Product 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-product', NULL, 'Product', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-product-main', 'menu-product', 'Product管理', 'C', '/product', 'product:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-product-create', 'menu-product-main', '新建', 'F', NULL, 'product:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-product-update', 'menu-product-main', '编辑', 'F', NULL, 'product:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-product-delete', 'menu-product-main', '删除', 'F', NULL, 'product:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/products，前端页面路径是 /product（按需改名）。
