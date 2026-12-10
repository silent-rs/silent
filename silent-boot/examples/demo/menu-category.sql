-- Category 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-category', NULL, 'Category', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-category-main', 'menu-category', 'Category管理', 'C', '/category', 'category:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-category-create', 'menu-category-main', '新建', 'F', NULL, 'category:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-category-update', 'menu-category-main', '编辑', 'F', NULL, 'category:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-category-delete', 'menu-category-main', '删除', 'F', NULL, 'category:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/categorys，前端页面路径是 /category（按需改名）。
