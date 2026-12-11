import { defineStore } from 'pinia'
import { ref } from 'vue'
import { authApi, menuApi } from '@/api'
import type { CurrentUser, MenuItem } from '@/api/types'

export interface MenuNode extends MenuItem {
  children: MenuNode[]
}

/** 把扁平菜单按 parentId 组装成树。 */
export function buildMenuTree(menus: MenuItem[]): MenuNode[] {
  const byId = new Map<string, MenuNode>()
  for (const m of menus) byId.set(m.id, { ...m, children: [] })
  const roots: MenuNode[] = []
  for (const node of byId.values()) {
    if (node.parentId && byId.has(node.parentId)) {
      byId.get(node.parentId)!.children.push(node)
    } else {
      roots.push(node)
    }
  }
  const sortRec = (nodes: MenuNode[]) => {
    nodes.sort((a, b) => a.sort - b.sort)
    nodes.forEach((n) => sortRec(n.children))
  }
  sortRec(roots)
  return roots
}

export const useAuthStore = defineStore('auth', () => {
  const user = ref<CurrentUser | null>(null)
  const menus = ref<MenuNode[]>([])
  const loaded = ref(false)

  async function fetchMe() {
    user.value = await authApi.me()
    loaded.value = true
    return user.value
  }

  async function fetchMenus() {
    // 菜单由后端 sys_menu 驱动；后端菜单为空时回退到内置菜单。
    try {
      const list = await menuApi.list()
      menus.value = buildMenuTree(list.filter((m) => m.menuType !== 'F' && m.status === 1))
    } catch {
      menus.value = []
    }
    return menus.value
  }

  async function login(username: string, password: string) {
    await authApi.login(username, password)
    await fetchMe()
    await fetchMenus()
  }

  async function logout() {
    try {
      await authApi.logout()
    } finally {
      user.value = null
      menus.value = []
      loaded.value = false
    }
  }

  function hasPerm(perm: string): boolean {
    if (!user.value) return false
    if (user.value.roles.includes('admin') || user.value.perms.includes('*:*:*')) return true
    return user.value.perms.includes(perm)
  }

  return { user, menus, loaded, fetchMe, fetchMenus, login, logout, hasPerm }
})
