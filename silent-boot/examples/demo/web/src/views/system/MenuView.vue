<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { menuApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const menusQuery = useQuery({ queryKey: ['menus'], queryFn: () => menuApi.list() })

const showCreate = ref(false)
const form = ref({ name: '', menuType: 'C', path: '', permission: '', sort: 0 })
const editingId = ref<string | null>(null)
const editForm = ref({ name: '', menuType: 'C', path: '', permission: '', sort: 0, status: 1 })

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() {
  queryClient.invalidateQueries({ queryKey: ['menus'] })
}

const createMut = useMutation({
  mutationFn: () => menuApi.create(form.value),
  onSuccess: () => {
    showCreate.value = false
    form.value = { name: '', menuType: 'C', path: '', permission: '', sort: 0 }
    invalidate()
  },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () => menuApi.update(editingId.value!, editForm.value),
  onSuccess: () => {
    editingId.value = null
    invalidate()
  },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (id: string) => menuApi.remove(id),
  onSuccess: invalidate,
  onError: showErr,
})

const typeLabels: Record<string, string> = { M: '目录', C: '菜单', F: '按钮' }

function openEdit(m: { id: string; name: string; menuType: string; path: string | null; permission: string | null; sort: number; status: number }) {
  editingId.value = m.id
  editForm.value = {
    name: m.name,
    menuType: m.menuType,
    path: m.path ?? '',
    permission: m.permission ?? '',
    sort: m.sort,
    status: m.status,
  }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">菜单管理</h1>
      <button
        v-if="auth.hasPerm('system:menu:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreate = true"
      >
        新建菜单
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">名称</th>
            <th class="px-4 py-2 font-medium">类型</th>
            <th class="px-4 py-2 font-medium">路径</th>
            <th class="px-4 py-2 font-medium">权限码</th>
            <th class="px-4 py-2 font-medium">排序</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="m in menusQuery.data.value ?? []" :key="m.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ m.name }}</td>
            <td class="px-4 py-2">{{ typeLabels[m.menuType] ?? m.menuType }}</td>
            <td class="px-4 py-2">{{ m.path || '-' }}</td>
            <td class="px-4 py-2">{{ m.permission || '-' }}</td>
            <td class="px-4 py-2">{{ m.sort }}</td>
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('system:menu:update')" class="text-primary hover:underline" @click="openEdit(m)">编辑</button>
              <button v-if="auth.hasPerm('system:menu:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(m.id)">删除</button>
            </td>
          </tr>
          <tr v-if="(menusQuery.data.value?.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建菜单</h2>
        <input v-model="form.name" required placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model="form.menuType" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option value="M">目录</option>
          <option value="C">菜单</option>
          <option value="F">按钮</option>
        </select>
        <input v-model="form.path" placeholder="路径（如 /system/user）" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.permission" placeholder="权限码（如 system:user:list）" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model.number="form.sort" type="number" placeholder="排序" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑菜单</h2>
        <input v-model="editForm.name" placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model="editForm.menuType" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option value="M">目录</option>
          <option value="C">菜单</option>
          <option value="F">按钮</option>
        </select>
        <input v-model="editForm.path" placeholder="路径" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editForm.permission" placeholder="权限码" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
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
