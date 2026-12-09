<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { configApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'
import type { ConfigItem } from '@/api/types'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const configsQuery = useQuery({ queryKey: ['configs'], queryFn: () => configApi.list() })

const showCreate = ref(false)
const form = ref({ configKey: '', configValue: '', remark: '' })
const editingId = ref<string | null>(null)
const editForm = ref({ configValue: '', remark: '' })

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() {
  queryClient.invalidateQueries({ queryKey: ['configs'] })
}

const createMut = useMutation({
  mutationFn: () => configApi.create(form.value),
  onSuccess: () => {
    showCreate.value = false
    form.value = { configKey: '', configValue: '', remark: '' }
    invalidate()
  },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () => configApi.update(editingId.value!, editForm.value),
  onSuccess: () => {
    editingId.value = null
    invalidate()
  },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (id: string) => configApi.remove(id),
  onSuccess: invalidate,
  onError: showErr,
})

function openEdit(c: ConfigItem) {
  editingId.value = c.id
  editForm.value = { configValue: c.configValue, remark: c.remark ?? '' }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">参数管理</h1>
      <button
        v-if="auth.hasPerm('system:config:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreate = true"
      >
        新建参数
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">键值对参数，业务代码按参数键读取。</p>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">参数键</th>
            <th class="px-4 py-2 font-medium">参数值</th>
            <th class="px-4 py-2 font-medium">内置</th>
            <th class="px-4 py-2 font-medium">备注</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="c in configsQuery.data.value ?? []" :key="c.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ c.configKey }}</td>
            <td class="max-w-md truncate px-4 py-2" :title="c.configValue">{{ c.configValue }}</td>
            <td class="px-4 py-2">{{ c.isBuiltin === 1 ? '是' : '否' }}</td>
            <td class="px-4 py-2">{{ c.remark || '-' }}</td>
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('system:config:update')" class="text-primary hover:underline" @click="openEdit(c)">编辑</button>
              <button v-if="auth.hasPerm('system:config:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(c.id)">删除</button>
            </td>
          </tr>
          <tr v-if="(configsQuery.data.value?.length ?? 0) === 0">
            <td colspan="5" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建参数</h2>
        <input v-model="form.configKey" required placeholder="参数键" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <textarea v-model="form.configValue" required rows="3" placeholder="参数值" class="w-full rounded-md border bg-background px-3 py-2 text-sm" />
        <input v-model="form.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑参数</h2>
        <textarea v-model="editForm.configValue" rows="3" placeholder="参数值" class="w-full rounded-md border bg-background px-3 py-2 text-sm" />
        <input v-model="editForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>
  </div>
</template>
