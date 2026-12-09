import { api } from './request'
import type { CurrentUser, GroupItem, MenuItem, PageResult, RoleItem, TokenPair, UserItem } from './types'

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
  create: (body: Record<string, unknown>) => api.post<RoleItem>('/api/system/role', body),
  update: (id: string, body: Record<string, unknown>) =>
    api.put<RoleItem>(`/api/system/role/${id}`, body),
  remove: (id: string) => api.delete<null>(`/api/system/role/${id}`),
  assignMenus: (id: string, menuIds: string[]) =>
    api.put<null>(`/api/system/role/${id}/menus`, { menuIds }),
  assignGroups: (id: string, groupIds: string[]) =>
    api.put<null>(`/api/system/role/${id}/groups`, { groupIds }),
}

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
