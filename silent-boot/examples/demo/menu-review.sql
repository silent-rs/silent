-- Review 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-review', NULL, 'Review', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-review-main', 'menu-review', 'Review管理', 'C', '/review', 'review:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-review-create', 'menu-review-main', '新建', 'F', NULL, 'review:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-review-update', 'menu-review-main', '编辑', 'F', NULL, 'review:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-review-delete', 'menu-review-main', '删除', 'F', NULL, 'review:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/reviews，前端页面路径是 /review（按需改名）。
