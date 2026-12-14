<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { jobApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'
const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')
const selectedJobId = ref('')
const jobsQuery = useQuery({ queryKey: ['jobs'], queryFn: () => jobApi.list() })
const logsQuery = useQuery({
  queryKey: ['job-logs', selectedJobId],
  queryFn: () => jobApi.logs(selectedJobId.value || undefined),
})
function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
const toggleMut = useMutation({
  mutationFn: (job: { id: string; status: number }) =>
    jobApi.update(job.id, { status: job.status === 1 ? 0 : 1 }),
  onSuccess: () => queryClient.invalidateQueries({ queryKey: ['jobs'] }),
  onError: showErr,
})
const removeMut = useMutation({
  mutationFn: (id: string) => jobApi.remove(id),
  onSuccess: () => {
    queryClient.invalidateQueries({ queryKey: ['jobs'] })
    queryClient.invalidateQueries({ queryKey: ['job-logs'] })
  },
  onError: showErr,
})
function mutexLabel(mutex: number) {
  return mutex === 2 ? '每节点一次' : '全集群一次'
}
function statusLabel(status: string) {
  if (status === 'success') return '成功'
  if (status === 'failed') return '失败'
  if (status === 'skipped') return '跳过（别的副本在执行）'
  return status
}
</script>
<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">定时任务</h1>
      <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="jobsQuery.refetch(); logsQuery.refetch()">刷新</button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">
      任务定义在 sys_job 表里（cron + handler 名字），处理函数在代码里注册。
      多副本下靠租约锁保证同一任务只执行一次；执行日志在下方。
    </p>
    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">名称</th>
            <th class="px-4 py-2 font-medium">Cron</th>
            <th class="px-4 py-2 font-medium">Handler</th>
            <th class="px-4 py-2 font-medium">互斥</th>
            <th class="px-4 py-2 font-medium">状态</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="job in jobsQuery.data.value ?? []"
            :key="job.id"
            class="cursor-pointer border-b last:border-0"
            :class="{ 'bg-accent/50': selectedJobId === job.id }"
            @click="selectedJobId = job.id"
          >
            <td class="px-4 py-2">{{ job.name }}</td>
            <td class="px-4 py-2 font-mono text-xs">{{ job.cron }}</td>
            <td class="px-4 py-2 font-mono text-xs">{{ job.handler }}</td>
            <td class="px-4 py-2">{{ mutexLabel(job.mutex) }}</td>
            <td class="px-4 py-2">{{ job.status === 1 ? '启用' : '停用' }}</td>
            <td class="px-4 py-2 text-right" @click.stop>
              <button
                v-if="auth.hasPerm('system:job:update')"
                class="mr-3 hover:underline"
                @click="toggleMut.mutate(job)"
              >
                {{ job.status === 1 ? '停用' : '启用' }}
              </button>
              <button
                v-if="auth.hasPerm('system:job:delete')"
                class="text-destructive hover:underline"
                @click="removeMut.mutate(job.id)"
              >
                删除
              </button>
            </td>
          </tr>
          <tr v-if="(jobsQuery.data.value?.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无定时任务</td>
          </tr>
        </tbody>
      </table>
    </div>

    <h2 class="text-lg font-semibold">执行日志{{ selectedJobId ? '' : '（全部任务）' }}</h2>
    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">任务</th>
            <th class="px-4 py-2 font-medium">Handler</th>
            <th class="px-4 py-2 font-medium">结果</th>
            <th class="px-4 py-2 font-medium">开始时间</th>
            <th class="px-4 py-2 font-medium">结束时间</th>
            <th class="px-4 py-2 font-medium">错误</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="log in logsQuery.data.value?.items ?? []" :key="log.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ log.jobName || log.jobId || '-' }}</td>
            <td class="px-4 py-2 font-mono text-xs">{{ log.handler || '-' }}</td>
            <td class="px-4 py-2">{{ statusLabel(log.status) }}</td>
            <td class="px-4 py-2">{{ log.startedAt }}</td>
            <td class="px-4 py-2">{{ log.finishedAt || '-' }}</td>
            <td class="max-w-xs truncate px-4 py-2 text-destructive" :title="log.errorMessage ?? ''">
              {{ log.errorMessage || '-' }}
            </td>
          </tr>
          <tr v-if="(logsQuery.data.value?.items?.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无执行日志</td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
