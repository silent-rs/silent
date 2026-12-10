<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { groupApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const groupsQuery = useQuery({ queryKey: ['groups'], queryFn: () => groupApi.list() })

const showCreate = ref(false)
const form = ref({ name: '', sort: 0, status: 1 })
const editingId = ref<string | null>(null)
const editForm = ref({ name: '', sort: 0, status: 1 })

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() {
  queryClient.invalidateQueries({ queryKey: ['groups'] })
}

const createMut = useMutation({
  mutationFn: () => groupApi.create(form.value),
  onSuccess: () => {
    showCreate.value = false
    form.value = { name: '', sort: 0, status: 1 }
    invalidate()
  },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () => groupApi.update(editingId.value!, editForm.value),
  onSuccess: () => {
    editingId.value = null
    invalidate()
  },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (id: string) => groupApi.remove(id),
  onSuccess: invalidate,
  onError: showErr,
})

function openEdit(g: { id: string; name: string; sort: number; status: number }) {
  editingId.value = g.id
  editForm.value = { name: g.name, sort: g.sort, status: g.status }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">组管理</h1>
      <button
        v-if="auth.hasPerm('system:group:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreate = true"
      >
        新建组
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">通用用户组：部门、团队、项目组都用它，通过层级（parentId）和数据范围控制可见范围。</p>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">名称</th>
            <th class="px-4 py-2 font-medium">排序</th>
            <th class="px-4 py-2 font-medium">状态</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="g in groupsQuery.data.value ?? []" :key="g.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ g.name }}</td>
            <td class="px-4 py-2">{{ g.sort }}</td>
            <td class="px-4 py-2">{{ g.status === 1 ? '正常' : '停用' }}</td>
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('system:group:update')" class="text-primary hover:underline" @click="openEdit(g)">编辑</button>
              <button v-if="auth.hasPerm('system:group:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(g.id)">删除</button>
            </td>
          </tr>
          <tr v-if="(groupsQuery.data.value?.length ?? 0) === 0">
            <td colspan="4" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建组</h2>
        <input v-model="form.name" required placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model.number="form.sort" type="number" placeholder="排序" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑组</h2>
        <input v-model="editForm.name" placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model.number="editForm.sort" type="number" placeholder="排序" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model.number="editForm.status" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">正常</option>
          <option :value="0">停用</option>
        </select>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>
  </div>
</template>
