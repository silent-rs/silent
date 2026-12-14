import { api } from './request'
import type {
  ConfigCenterStatus,
  ConfigItem,
  CurrentUser,
  DataTable,
  DictDataItem,
  DictTypeItem,
  GroupItem,
  JobItem,
  JobLogItem,
  LoginLogItem,
  MenuItem,
  OnlineUserItem,
  OperationLogItem,
  PageResult,
  RoleDetail,
  RoleItem,
  TokenPair,
  UserItem,
} from './types'

export const authApi = {
  login: (username: string, password: string) =>
    api.post<TokenPair>('/api/auth/login', { username, password }),
  refresh: () => api.post<TokenPair>('/api/auth/refresh'),
  logout: () => api.post<null>('/api/auth/logout'),
  me: () => api.get<CurrentUser>('/api/auth/me'),
}

export const userApi = {
  list: (keyword?: string, page = 1, pageSize = 20) => {
    const qs = new URLSearchParams({ page: String(page), pageSize: String(pageSize) })
    if (keyword) qs.set('keyword', keyword)
    return api.get<PageResult<UserItem>>(`/api/system/user?${qs}`)
  },
  get: (id: string) => api.get<UserItem>(`/api/system/user/${id}`),
  create: (body: Record<string, unknown>) => api.post<UserItem>('/api/system/user', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<UserItem>(`/api/system/user/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/user/${id}`),
  assignRoles: (id: string, roleCodes: string[]) =>
    api.put<null>(`/api/system/user/${id}/roles`, { roleCodes }),
  resetPassword: (id: string, password: string) =>
    api.post<null>(`/api/system/user/${id}/reset-password`, { password }),
  forceLogout: (id: string) => api.post<null>(`/api/system/user/${id}/force-logout`),
}

export const roleApi = {
  list: () => api.get<RoleItem[]>('/api/system/role'),
  get: (id: string) => api.get<RoleDetail>(`/api/system/role/${id}`),
  create: (body: Record<string, unknown>) => api.post<RoleItem>('/api/system/role', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<RoleItem>(`/api/system/role/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/role/${id}`),
  assignMenus: (id: string, menuIds: string[]) =>
    api.put<null>(`/api/system/role/${id}/menus`, { menuIds }),
  assignGroups: (id: string, groupIds: string[]) =>
    api.put<null>(`/api/system/role/${id}/groups`, { groupIds }),
}

// 菜单管理：列表读取供动态菜单和角色分配菜单使用，写操作供菜单管理页使用。
export const menuApi = {
  list: () => api.get<MenuItem[]>('/api/system/menu'),
  create: (body: Record<string, unknown>) => api.post<MenuItem>('/api/system/menu', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<MenuItem>(`/api/system/menu/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/menu/${id}`),
}

export const groupApi = {
  list: () => api.get<GroupItem[]>('/api/system/group'),
  create: (body: Record<string, unknown>) => api.post<GroupItem>('/api/system/group', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<GroupItem>(`/api/system/group/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/group/${id}`),
}

export const dictApi = {
  listTypes: () => api.get<DictTypeItem[]>('/api/system/dict'),
  createType: (body: Record<string, unknown>) => api.post<DictTypeItem>('/api/system/dict', body),
  updateType: (id: string, body: Record<string, unknown>) =>
    api.put<DictTypeItem>(`/api/system/dict/${id}`, body),
  removeType: (id: string) => api.delete<null>(`/api/system/dict/${id}`),
  listData: (dictType: string) =>
    api.get<DictDataItem[]>(`/api/system/dict/data?dictType=${encodeURIComponent(dictType)}`),
  createData: (body: Record<string, unknown>) =>
    api.post<DictDataItem>('/api/system/dict/data', body),
  updateData: (id: string, body: Record<string, unknown>) =>
    api.put<DictDataItem>(`/api/system/dict/data/${id}`, body),
  removeData: (id: string) => api.delete<null>(`/api/system/dict/data/${id}`),
}

export const logApi = {
  operation: (keyword?: string, page = 1, pageSize = 20) => {
    const qs = new URLSearchParams({ page: String(page), pageSize: String(pageSize) })
    if (keyword) qs.set('keyword', keyword)
    return api.get<PageResult<OperationLogItem>>(`/api/system/log/operation?${qs}`)
  },
  login: (keyword?: string, page = 1, pageSize = 20) => {
    const qs = new URLSearchParams({ page: String(page), pageSize: String(pageSize) })
    if (keyword) qs.set('keyword', keyword)
    return api.get<PageResult<LoginLogItem>>(`/api/system/log/login?${qs}`)
  },
}

export const onlineApi = {
  list: () => api.get<OnlineUserItem[]>('/api/system/online'),
  forceLogout: (userId: string) =>
    api.post<null>(`/api/system/online/${userId}/force-logout`),
}

export const configApi = {
  list: () => api.get<ConfigItem[]>('/api/system/config'),
  create: (body: Record<string, unknown>) => api.post<ConfigItem>('/api/system/config', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<ConfigItem>(`/api/system/config/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/config/${id}`),
}
export const configCenterApi = {
  status: () => api.get<ConfigCenterStatus>('/api/system/config-center'),
  reload: () =>
    api.post<{ outcome: string; version: number }>('/api/system/config-center/reload'),
}
export const jobApi = {
  list: () => api.get<JobItem[]>('/api/system/job'),
  create: (body: Record<string, unknown>) => api.post<JobItem>('/api/system/job', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<JobItem>(`/api/system/job/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/job/${id}`),
  logs: (jobId?: string, page = 1, pageSize = 20) => {
    const qs = new URLSearchParams({ page: String(page), pageSize: String(pageSize) })
    if (jobId) qs.set('jobId', jobId)
    return api.get<PageResult<JobLogItem>>(`/api/system/job/log?${qs}`)
  },
}
export const dataApi = {
  tables: () => api.get<DataTable[]>('/api/data'),
  rows: (table: string, page = 1, pageSize = 20) =>
    api.get<PageResult<Record<string, unknown>>>(
      `/api/data/${encodeURIComponent(table)}?page=${page}&pageSize=${pageSize}`,
    ),
  create: (table: string, body: Record<string, unknown>) =>
    api.post<Record<string, unknown>>(`/api/data/${encodeURIComponent(table)}`, body),
  update: (table: string, pk: string, body: Record<string, unknown>) =>
    api.put<Record<string, unknown>>(
      `/api/data/${encodeURIComponent(table)}/${encodeURIComponent(pk)}`,
      body,
    ),
  remove: (table: string, pk: string) =>
    api.delete<null>(`/api/data/${encodeURIComponent(table)}/${encodeURIComponent(pk)}`),
}
