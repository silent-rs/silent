<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { onlineApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const onlineQuery = useQuery({ queryKey: ['online-users'], queryFn: () => onlineApi.list() })

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}

const forceMut = useMutation({
  mutationFn: (userId: string) => onlineApi.forceLogout(userId),
  onSuccess: () => queryClient.invalidateQueries({ queryKey: ['online-users'] }),
  onError: showErr,
})
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">在线用户</h1>
      <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="onlineQuery.refetch()">刷新</button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">当前持有未过期访问令牌的用户（按用户聚合，取最近一次登录）。</p>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">用户名</th>
            <th class="px-4 py-2 font-medium">登录 IP</th>
            <th class="px-4 py-2 font-medium">登录时间</th>
            <th class="px-4 py-2 font-medium">令牌过期</th>
            <th class="px-4 py-2 font-medium">User-Agent</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="u in onlineQuery.data.value ?? []" :key="u.userId" class="border-b last:border-0">
            <td class="px-4 py-2">{{ u.username || u.userId }}</td>
            <td class="px-4 py-2">{{ u.ip || '-' }}</td>
            <td class="px-4 py-2">{{ u.loginAt }}</td>
            <td class="px-4 py-2">{{ u.expiresAt }}</td>
            <td class="max-w-xs truncate px-4 py-2" :title="u.userAgent ?? ''">{{ u.userAgent || '-' }}</td>
            <td class="px-4 py-2 text-right">
              <button
                v-if="auth.hasPerm('system:online:force-logout')"
                class="text-destructive hover:underline"
                @click="forceMut.mutate(u.userId)"
              >
                强制下线
              </button>
            </td>
          </tr>
          <tr v-if="(onlineQuery.data.value?.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无在线用户</td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
