import { createApp } from 'vue'
import { createPinia } from 'pinia'
import { VueQueryPlugin } from '@tanstack/vue-query'
import App from './App.vue'
import { router } from './router'
import { setUnauthorizedHandler } from './api/request'
import { useAuthStore } from './stores/auth'
import './style.css'

const app = createApp(App)
const pinia = createPinia()
app.use(pinia)
app.use(VueQueryPlugin)
app.use(router)

// 401 时跳登录页（请求层 refresh 重试失败后触发）。
setUnauthorizedHandler(() => {
  const auth = useAuthStore()
  auth.user = null
  auth.loaded = false
  if (router.currentRoute.value.name !== 'login') {
    router.push({ name: 'login', query: { redirect: router.currentRoute.value.fullPath } })
  }
})

// v-permission 指令：无权限时隐藏元素。
app.directive('permission', {
  mounted(el: HTMLElement, binding: { value: string }) {
    const auth = useAuthStore()
    if (!auth.hasPerm(binding.value)) {
      el.style.display = 'none'
    }
  },
})

app.mount('#app')
