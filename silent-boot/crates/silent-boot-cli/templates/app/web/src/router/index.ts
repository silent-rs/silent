import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import { useAuthStore } from '@/stores/auth'

const routes: RouteRecordRaw[] = [
  {
    path: '/login',
    name: 'login',
    component: () => import('@/views/LoginView.vue'),
    meta: { public: true },
  },
  {
    path: '/',
    component: () => import('@/layouts/MainLayout.vue'),
    children: [
      {
        path: '',
        name: 'home',
        component: () => import('@/views/HomeView.vue'),
      },
      {
        path: 'system/user',
        name: 'system-user',
        component: () => import('@/views/system/UserView.vue'),
        meta: { perm: 'system:user:list' },
      },
      {
        path: 'system/role',
        name: 'system-role',
        component: () => import('@/views/system/RoleView.vue'),
        meta: { perm: 'system:role:list' },
      },
      {
        path: 'system/menu',
        name: 'system-menu',
        component: () => import('@/views/system/MenuView.vue'),
        meta: { perm: 'system:menu:list' },
      },
      {
        path: 'system/group',
        name: 'system-group',
        component: () => import('@/views/system/GroupView.vue'),
        meta: { perm: 'system:group:list' },
      },
      {
        path: 'system/dict',
        name: 'system-dict',
        component: () => import('@/views/system/DictView.vue'),
        meta: { perm: 'system:dict:list' },
      },
      {
        path: 'system/log',
        name: 'system-log',
        component: () => import('@/views/system/LogView.vue'),
        meta: { perm: 'system:log:list' },
      },
      {
        path: 'system/online',
        name: 'system-online',
        component: () => import('@/views/system/OnlineView.vue'),
        meta: { perm: 'system:online:list' },
      },
      {
        path: 'system/config',
        name: 'system-config',
        component: () => import('@/views/system/ConfigView.vue'),
        meta: { perm: 'system:config:list' },
      },
      {
        path: 'system/config-center',
        name: 'system-config-center',
        component: () => import('@/views/system/ConfigCenterView.vue'),
        meta: { perm: 'system:config-center:list' },
      },
      {
        path: 'system/job',
        name: 'system-job',
        component: () => import('@/views/system/JobView.vue'),
        meta: { perm: 'system:job:list' },
      },
      {
        path: 'system/data',
        name: 'system-data',
        component: () => import('@/views/system/DataView.vue'),
        meta: { perm: 'system:data:list' },
      },
    ],
  },
]

export const router = createRouter({
  history: createWebHistory(),
  routes,
})

router.beforeEach(async (to) => {
  const auth = useAuthStore()
  if (to.meta.public) return true
  if (!auth.loaded) {
    try {
      await auth.fetchMe()
      await auth.fetchMenus()
    } catch {
      return { name: 'login', query: { redirect: to.fullPath } }
    }
  }
  if (!auth.user) {
    return { name: 'login', query: { redirect: to.fullPath } }
  }
  const perm = to.meta.perm as string | undefined
  if (perm && !auth.hasPerm(perm)) {
    return { name: 'home' }
  }
  return true
})
