<script setup lang="ts">
import { ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import { ApiError } from '@/api/request'

const router = useRouter()
const route = useRoute()
const auth = useAuthStore()

const username = ref('')
const password = ref('')
const error = ref('')
const loading = ref(false)

async function onSubmit() {
  error.value = ''
  loading.value = true
  try {
    await auth.login(username.value, password.value)
    const redirect = (route.query.redirect as string) || '/'
    router.push(redirect)
  } catch (e) {
    error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <div class="flex min-h-screen items-center justify-center bg-background">
    <form class="w-full max-w-sm space-y-4 rounded-lg border bg-card p-6 shadow-sm" @submit.prevent="onSubmit">
      <h1 class="text-xl font-semibold">登录</h1>
      <div class="space-y-1">
        <label class="text-sm font-medium" for="username">用户名</label>
        <input
          id="username"
          v-model="username"
          class="h-9 w-full rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
          placeholder="用户名"
          required
        />
      </div>
      <div class="space-y-1">
        <label class="text-sm font-medium" for="password">密码</label>
        <input
          id="password"
          v-model="password"
          type="password"
          class="h-9 w-full rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
          placeholder="密码"
          required
        />
      </div>
      <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
      <button
        type="submit"
        :disabled="loading"
        class="h-9 w-full rounded-md bg-primary text-sm font-medium text-primary-foreground hover:bg-primary/90 disabled:opacity-50"
      >
        {{ loading ? '登录中…' : '登录' }}
      </button>
      <p class="text-center text-sm">
        <a href="/api/auth/oidc/login" class="text-primary hover:underline">用 OIDC 登录</a>
      </p>
    </form>
  </div>
</template>
