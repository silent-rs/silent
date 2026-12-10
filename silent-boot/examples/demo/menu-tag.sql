-- Tag 菜单（由 generate module 生成）。执行后在角色管理里分配给角色。
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-tag', NULL, 'Tag', 'M', NULL, NULL, 10, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-tag-main', 'menu-tag', 'Tag管理', 'C', '/tag', 'tag:list', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-tag-create', 'menu-tag-main', '新建', 'F', NULL, 'tag:create', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-tag-update', 'menu-tag-main', '编辑', 'F', NULL, 'tag:update', 1, 1, 1, datetime('now'), datetime('now'));
INSERT INTO sys_menu (id, parent_id, name, menu_type, path, permission, sort, visible, status, created_at, updated_at)
VALUES ('menu-tag-delete', 'menu-tag-main', '删除', 'F', NULL, 'tag:delete', 1, 1, 1, datetime('now'), datetime('now'));
-- 路由路径是 /api/tags，前端页面路径是 /tag（按需改名）。
