<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { configCenterApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

// 配置中心页：查看当前 Provider 与版本，触发重读配置。
// 配置不落库：改 config/app.toml 后点“重读配置”（或执行 bin reload）即可生效。
const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const statusQuery = useQuery({
  queryKey: ['config-center-status'],
  queryFn: () => configCenterApi.status(),
})

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() {
  queryClient.invalidateQueries({ queryKey: ['config-center-status'] })
}

const reloadMut = useMutation({
  mutationFn: () => configCenterApi.reload(),
  onSuccess: invalidate,
  onError: showErr,
})
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">配置中心</h1>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>

    <div class="rounded-lg border bg-card p-4 text-sm">
      <div class="grid grid-cols-2 gap-2">
        <span class="text-muted-foreground">Provider</span>
        <span>{{ statusQuery.data.value?.provider ?? '-' }}</span>
        <span class="text-muted-foreground">当前版本</span>
        <span>{{ statusQuery.data.value?.version ?? '-' }}</span>
        <span class="text-muted-foreground">最近错误</span>
        <span>{{ statusQuery.data.value?.lastError ?? '无' }}</span>
        <span class="text-muted-foreground">状态</span>
        <span v-if="statusQuery.data.value?.failed" class="text-destructive">
          配置异常，自愈重试中（改对配置后自动恢复）
        </span>
        <span v-else>正常</span>
      </div>
    </div>

    <div
      v-if="auth.hasPerm('system:config-center:publish')"
      class="space-y-2 rounded-lg border bg-card p-4"
    >
      <h2 class="font-medium">重读配置</h2>
      <p class="text-sm text-muted-foreground">
        配置不落库：修改 <code>config/app.toml</code>（或环境变量）后点这里重读，
        或在应用目录执行 <code>bin reload</code>。非法配置会被拒绝并保留旧值；
        <code>server</code>/<code>database</code> 等项变化需重启生效。
      </p>
      <button
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="reloadMut.mutate()"
      >
        重读配置
      </button>
    </div>
  </div>
</template>
