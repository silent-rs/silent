<script setup lang="ts">
import { computed, ref } from 'vue'
import { useQuery } from '@tanstack/vue-query'
import { logApi } from '@/api'
import { ApiError } from '@/api/request'

const tab = ref<'operation' | 'login'>('operation')
const keyword = ref('')
const page = ref(1)
const pageSize = ref(20)

const operationQuery = useQuery({
  queryKey: ['operation-logs', keyword, page, pageSize],
  queryFn: () => logApi.operation(keyword.value || undefined, page.value, pageSize.value),
  enabled: () => tab.value === 'operation',
})
const loginQuery = useQuery({
  queryKey: ['login-logs', keyword, page, pageSize],
  queryFn: () => logApi.login(keyword.value || undefined, page.value, pageSize.value),
  enabled: () => tab.value === 'login',
})

function formatErr(e: unknown): string {
  return e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
const activeError = computed(() => {
  const q = tab.value === 'operation' ? operationQuery.error.value : loginQuery.error.value
  return q ? formatErr(q) : ''
})
function switchTab(t: 'operation' | 'login') {
  tab.value = t
  page.value = 1
}
</script>

<template>
  <div class="space-y-4">
    <h1 class="text-2xl font-semibold">日志管理</h1>
    <p v-if="activeError" class="text-sm text-destructive">{{ activeError }}</p>
    <p class="text-sm text-muted-foreground">写操作自动记操作日志，登录成功/失败记登录日志（只读）。</p>

    <div class="flex gap-2">
      <button
        class="h-9 rounded-md px-4 text-sm font-medium"
        :class="tab === 'operation' ? 'bg-primary text-primary-foreground' : 'border hover:bg-accent'"
        @click="switchTab('operation')"
      >
        操作日志
      </button>
      <button
        class="h-9 rounded-md px-4 text-sm font-medium"
        :class="tab === 'login' ? 'bg-primary text-primary-foreground' : 'border hover:bg-accent'"
        @click="switchTab('login')"
      >
        登录日志
      </button>
    </div>

    <div class="flex gap-2">
      <input
        v-model="keyword"
        class="h-9 w-64 rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
        :placeholder="tab === 'operation' ? '搜索用户名/模块/路径' : '搜索用户名'"
        @keyup.enter="page = 1"
      />
      <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="page = 1">搜索</button>
    </div>

    <div v-if="tab === 'operation'" class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">时间</th>
            <th class="px-4 py-2 font-medium">用户</th>
            <th class="px-4 py-2 font-medium">模块</th>
            <th class="px-4 py-2 font-medium">操作</th>
            <th class="px-4 py-2 font-medium">IP</th>
            <th class="px-4 py-2 font-medium">结果</th>
            <th class="px-4 py-2 font-medium">耗时</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="l in operationQuery.data.value?.items ?? []" :key="l.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ l.createdAt }}</td>
            <td class="px-4 py-2">{{ l.username || '-' }}</td>
            <td class="px-4 py-2">{{ l.module || '-' }}</td>
            <td class="px-4 py-2" :title="l.errorMessage ?? ''">{{ l.operation || '-' }}</td>
            <td class="px-4 py-2">{{ l.ip || '-' }}</td>
            <td class="px-4 py-2">{{ l.result }}</td>
            <td class="px-4 py-2">{{ l.durationMs ?? '-' }}ms</td>
          </tr>
          <tr v-if="(operationQuery.data.value?.items.length ?? 0) === 0">
            <td colspan="7" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="tab === 'login'" class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">时间</th>
            <th class="px-4 py-2 font-medium">用户</th>
            <th class="px-4 py-2 font-medium">IP</th>
            <th class="px-4 py-2 font-medium">User-Agent</th>
            <th class="px-4 py-2 font-medium">结果</th>
            <th class="px-4 py-2 font-medium">错误信息</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="l in loginQuery.data.value?.items ?? []" :key="l.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ l.createdAt }}</td>
            <td class="px-4 py-2">{{ l.username || '-' }}</td>
            <td class="px-4 py-2">{{ l.ip || '-' }}</td>
            <td class="max-w-xs truncate px-4 py-2" :title="l.userAgent ?? ''">{{ l.userAgent || '-' }}</td>
            <td class="px-4 py-2">{{ l.result }}</td>
            <td class="px-4 py-2">{{ l.errorMessage || '-' }}</td>
          </tr>
          <tr v-if="(loginQuery.data.value?.items.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="flex items-center justify-between text-sm text-muted-foreground">
      <span>共 {{ (tab === 'operation' ? operationQuery.data.value?.total : loginQuery.data.value?.total) ?? 0 }} 条</span>
      <div class="flex gap-2">
        <button class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40" :disabled="page <= 1" @click="page--">上一页</button>
        <span class="px-2 py-1">第 {{ page }} 页</span>
        <button
          class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40"
          :disabled="((tab === 'operation' ? operationQuery.data.value?.items.length : loginQuery.data.value?.items.length) ?? 0) < pageSize"
          @click="page++"
        >
          下一页
        </button>
      </div>
    </div>
  </div>
</template>
