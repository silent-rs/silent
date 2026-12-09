<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router'
import { useAuthStore, type MenuNode } from '@/stores/auth'
import { ChevronRight, Home, LogOut, Settings } from 'lucide-vue-next'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()

// 后端菜单为空时回退到内置菜单（系统管理九页）。
const fallbackMenus: MenuNode[] = [
  {
    id: 'sys',
    parentId: null,
    name: '系统管理',
    menuType: 'M',
    path: null,
    component: null,
    permission: null,
    icon: null,
    sort: 0,
    visible: 1,
    status: 1,
    children: [
      { id: 'sys-user', parentId: 'sys', name: '用户管理', menuType: 'C', path: '/system/user', component: null, permission: 'system:user:list', icon: null, sort: 1, visible: 1, status: 1, children: [] },
      { id: 'sys-role', parentId: 'sys', name: '角色管理', menuType: 'C', path: '/system/role', component: null, permission: 'system:role:list', icon: null, sort: 2, visible: 1, status: 1, children: [] },
      { id: 'sys-menu', parentId: 'sys', name: '菜单管理', menuType: 'C', path: '/system/menu', component: null, permission: 'system:menu:list', icon: null, sort: 3, visible: 1, status: 1, children: [] },
      { id: 'sys-group', parentId: 'sys', name: '组管理', menuType: 'C', path: '/system/group', component: null, permission: 'system:group:list', icon: null, sort: 4, visible: 1, status: 1, children: [] },
      { id: 'sys-dict', parentId: 'sys', name: '字典管理', menuType: 'C', path: '/system/dict', component: null, permission: 'system:dict:list', icon: null, sort: 5, visible: 1, status: 1, children: [] },
      { id: 'sys-config', parentId: 'sys', name: '参数管理', menuType: 'C', path: '/system/config', component: null, permission: 'system:config:list', icon: null, sort: 6, visible: 1, status: 1, children: [] },
      { id: 'sys-log', parentId: 'sys', name: '日志管理', menuType: 'C', path: '/system/log', component: null, permission: 'system:log:list', icon: null, sort: 7, visible: 1, status: 1, children: [] },
      { id: 'sys-online', parentId: 'sys', name: '在线用户', menuType: 'C', path: '/system/online', component: null, permission: 'system:online:list', icon: null, sort: 8, visible: 1, status: 1, children: [] },
      { id: 'sys-data', parentId: 'sys', name: '数据管理', menuType: 'C', path: '/system/data', component: null, permission: 'system:data:list', icon: null, sort: 9, visible: 1, status: 1, children: [] },
    ],
  },
]

const menus = computed(() => (auth.menus.length > 0 ? auth.menus : fallbackMenus))

function isActive(path: string | null) {
  return path !== null && route.path === path
}

async function onLogout() {
  await auth.logout()
  router.push({ name: 'login' })
}
</script>

<template>
  <div class="flex min-h-screen bg-background text-foreground">
    <!-- 侧边菜单 -->
    <aside class="flex w-56 shrink-0 flex-col border-r bg-card">
      <div class="flex h-14 items-center gap-2 border-b px-4 font-semibold">
        <Settings class="h-5 w-5" />
        <span>{{ name }} 管理后台</span>
      </div>
      <nav class="flex-1 space-y-1 overflow-y-auto p-2">
        <RouterLink
          to="/"
          class="flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-accent"
          :class="{ 'bg-accent font-medium': route.path === '/' }"
        >
          <Home class="h-4 w-4" /> 首页
        </RouterLink>
        <template v-for="menu in menus" :key="menu.id">
          <div v-if="menu.children.length" class="px-3 pt-3 pb-1 text-xs font-medium text-muted-foreground">
            {{ menu.name }}
          </div>
          <RouterLink
            v-for="child in menu.children.length ? menu.children : [menu]"
            :key="child.id"
            :to="child.path ?? '/'"
            class="flex items-center justify-between rounded-md px-3 py-2 text-sm hover:bg-accent"
            :class="{ 'bg-accent font-medium': isActive(child.path) }"
          >
            <span>{{ child.name }}</span>
            <ChevronRight class="h-3.5 w-3.5 text-muted-foreground" />
          </RouterLink>
        </template>
      </nav>
      <div class="border-t p-3 text-sm">
        <div class="truncate font-medium">{{ auth.user?.nickname || auth.user?.username }}</div>
        <div class="truncate text-xs text-muted-foreground">{{ auth.user?.username }}</div>
        <button
          class="mt-2 flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground"
          @click="onLogout"
        >
          <LogOut class="h-3.5 w-3.5" /> 退出登录
        </button>
      </div>
    </aside>
    <!-- 主区域 -->
    <main class="min-w-0 flex-1">
      <header class="flex h-14 items-center border-b px-6 text-sm text-muted-foreground">
        {{ route.meta.title ?? '管理后台' }}
      </header>
      <div class="p-6">
        <RouterView />
      </div>
    </main>
  </div>
</template>
