// 后端统一响应包络（见 silent-boot docs/design.md §5）。
export interface Envelope<T> {
  code: number
  message: string
  data: T
  traceId: string
}

export interface PageResult<T> {
  page: number
  pageSize: number
  total: number
  items: T[]
}

export interface PageQuery {
  page?: number
  pageSize?: number
}

export interface CurrentUser {
  userId: string
  username: string
  nickname: string | null
  groupId: string | null
  roles: string[]
  perms: string[]
  dataScope: number
}

export interface TokenPair {
  accessToken: string
  refreshToken: string
  tokenType: string
  expiresIn: number
}

export interface UserItem {
  id: string
  deptId?: string | null
  groupId?: string | null
  username: string
  nickname: string | null
  email: string | null
  phone: string | null
  status: number
  lastLoginAt: string | null
  createdAt: string
  updatedAt: string
  roleCodes?: string[]
}

export interface RoleItem {
  id: string
  name: string
  code: string
  sort: number
  status: number
  dataScope: number
  remark: string | null
}

export interface RoleDetail extends RoleItem {
  menuIds: string[]
  groupIds: string[]
}

export interface MenuItem {
  id: string
  parentId: string | null
  name: string
  menuType: string
  path: string | null
  component: string | null
  permission: string | null
  icon: string | null
  sort: number
  visible: number
  status: number
}

export interface GroupItem {
  id: string
  parentId: string | null
  name: string
  sort: number
  status: number
}

export interface DictTypeItem {
  id: string
  name: string
  dictType: string
  status: number
  remark: string | null
}

export interface DictDataItem {
  id: string
  dictType: string
  label: string
  value: string
  sort: number
  status: number
  remark: string | null
}

export interface OperationLogItem {
  id: string
  userId: string | null
  username: string | null
  module: string | null
  operation: string | null
  method: string | null
  path: string | null
  ip: string | null
  userAgent: string | null
  traceId: string | null
  result: string
  errorMessage: string | null
  durationMs: number | null
  createdAt: string
}

export interface LoginLogItem {
  id: string
  userId: string | null
  username: string | null
  ip: string | null
  userAgent: string | null
  traceId: string | null
  result: string
  errorMessage: string | null
  createdAt: string
}

export interface OnlineUserItem {
  userId: string
  username: string
  ip: string | null
  userAgent: string | null
  loginAt: string
  expiresAt: string
}

export interface DataColumn {
  name: string
  label: string
  columnType: string
  notNull: boolean
  primaryKey: boolean
  serverManaged: boolean
}

export interface DataTable {
  name: string
  label: string
  autoIncrement: boolean
  primaryKey: string[]
  columns: DataColumn[]
}
export interface ConfigItem {
  id: string
  configKey: string
  configValue: string
  isBuiltin: number
  remark: string | null
}
export interface ConfigCenterStatus {
  provider: string
  version: number
  lastError: string | null
  failed: boolean
}
export interface JobItem {
  id: string
  name: string
  cron: string
  handler: string
  /** 1 全集群一次，2 每节点一次。 */
  mutex: number
  /** 1 启用，0 停用。 */
  status: number
  remark: string | null
  createdAt: string
  updatedAt: string
}
export interface JobLogItem {
  id: string
  jobId: string | null
  jobName: string | null
  handler: string | null
  /** success / failed / skipped。 */
  status: string
  errorMessage: string | null
  startedAt: string
  finishedAt: string | null
}
