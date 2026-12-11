<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { configCenterApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

// 配置中心页：查看当前 Provider 与版本，发布新快照、按版本回滚。
const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')
const content = ref('')
const rollbackVersion = ref('')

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

const publishMut = useMutation({
  mutationFn: () => configCenterApi.publish(content.value),
  onSuccess: () => {
    content.value = ''
    invalidate()
  },
  onError: showErr,
})
const rollbackMut = useMutation({
  mutationFn: () => configCenterApi.rollback(Number(rollbackVersion.value)),
  onSuccess: () => {
    rollbackVersion.value = ''
    invalidate()
  },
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
      </div>
    </div>

    <div v-if="auth.hasPerm('system:config-center:publish')" class="space-y-2 rounded-lg border bg-card p-4">
      <h2 class="font-medium">发布新配置</h2>
      <p class="text-sm text-muted-foreground">
        整份配置快照的 TOML 原文。发布后各副本在轮询间隔内热更新；非法配置会被拒绝并保留旧值。
      </p>
      <textarea
        v-model="content"
        rows="10"
        placeholder="[log]&#10;level = &quot;debug&quot;"
        class="w-full rounded-md border bg-background px-3 py-2 font-mono text-sm"
      />
      <button
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90 disabled:opacity-40"
        :disabled="!content.trim()"
        @click="publishMut.mutate()"
      >
        发布
      </button>
    </div>

    <div v-if="auth.hasPerm('system:config-center:rollback')" class="space-y-2 rounded-lg border bg-card p-4">
      <h2 class="font-medium">回滚到指定版本</h2>
      <p class="text-sm text-muted-foreground">把旧版本内容重新发布为新版本，不改历史记录。</p>
      <div class="flex gap-2">
        <input
          v-model="rollbackVersion"
          type="number"
          placeholder="版本号"
          class="h-9 w-40 rounded-md border bg-background px-3 text-sm"
        />
        <button
          class="h-9 rounded-md border px-4 text-sm hover:bg-accent disabled:opacity-40"
          :disabled="!rollbackVersion"
          @click="rollbackMut.mutate()"
        >
          回滚
        </button>
      </div>
    </div>
  </div>
</template>
