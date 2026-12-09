<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { groupApi, menuApi, roleApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const rolesQuery = useQuery({ queryKey: ['roles'], queryFn: () => roleApi.list() })
const menusQuery = useQuery({ queryKey: ['menus'], queryFn: () => menuApi.list() })
const groupsQuery = useQuery({ queryKey: ['groups'], queryFn: () => groupApi.list() })

const showCreate = ref(false)
const form = ref({ name: '', code: '', sort: 0, status: 1, dataScope: 5, remark: '' })
const editingId = ref<string | null>(null)
const editForm = ref({ name: '', sort: 0, status: 1, dataScope: 5, remark: '' })
const assignMenusId = ref<string | null>(null)
const selectedMenus = ref<string[]>([])
const assignGroupsId = ref<string | null>(null)
const selectedGroups = ref<string[]>([])

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() {
  queryClient.invalidateQueries({ queryKey: ['roles'] })
}

const createMut = useMutation({
  mutationFn: () => roleApi.create(form.value),
  onSuccess: () => {
    showCreate.value = false
    form.value = { name: '', code: '', sort: 0, status: 1, dataScope: 5, remark: '' }
    invalidate()
  },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () => roleApi.update(editingId.value!, editForm.value),
  onSuccess: () => {
    editingId.value = null
    invalidate()
  },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (id: string) => roleApi.remove(id),
  onSuccess: invalidate,
  onError: showErr,
})
const assignMenusMut = useMutation({
  mutationFn: () => roleApi.assignMenus(assignMenusId.value!, selectedMenus.value),
  onSuccess: () => {
    assignMenusId.value = null
  },
  onError: showErr,
})
const assignGroupsMut = useMutation({
  mutationFn: () => roleApi.assignGroups(assignGroupsId.value!, selectedGroups.value),
  onSuccess: () => {
    assignGroupsId.value = null
  },
  onError: showErr,
})

const scopeLabels: Record<number, string> = {
  1: '全部',
  2: '自定义组',
  3: '本组',
  4: '本组及以下',
  5: '仅本人',
}

function openEdit(r: { id: string; name: string; sort: number; status: number; dataScope: number; remark: string | null }) {
  editingId.value = r.id
  editForm.value = { name: r.name, sort: r.sort, status: r.status, dataScope: r.dataScope, remark: r.remark ?? '' }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">角色管理</h1>
      <button
        v-if="auth.hasPerm('system:role:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreate = true"
      >
        新建角色
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">名称</th>
            <th class="px-4 py-2 font-medium">编码</th>
            <th class="px-4 py-2 font-medium">数据范围</th>
            <th class="px-4 py-2 font-medium">状态</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in rolesQuery.data.value ?? []" :key="r.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ r.name }}</td>
            <td class="px-4 py-2">{{ r.code }}</td>
            <td class="px-4 py-2">{{ scopeLabels[r.dataScope] ?? r.dataScope }}</td>
            <td class="px-4 py-2">{{ r.status === 1 ? '正常' : '停用' }}</td>
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('system:role:update')" class="text-primary hover:underline" @click="openEdit(r)">编辑</button>
              <button v-if="auth.hasPerm('system:role:assign')" class="text-primary hover:underline" @click="assignMenusId = r.id; selectedMenus = []">分配菜单</button>
              <button v-if="auth.hasPerm('system:role:assign')" class="text-primary hover:underline" @click="assignGroupsId = r.id; selectedGroups = []">分配组</button>
              <button v-if="auth.hasPerm('system:role:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(r.id)">删除</button>
            </td>
          </tr>
          <tr v-if="(rolesQuery.data.value?.length ?? 0) === 0">
            <td colspan="5" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建角色</h2>
        <input v-model="form.name" required placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.code" required placeholder="编码（如 editor）" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model.number="form.dataScope" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">全部</option>
          <option :value="2">自定义组</option>
          <option :value="3">本组</option>
          <option :value="4">本组及以下</option>
          <option :value="5">仅本人</option>
        </select>
        <input v-model="form.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑角色</h2>
        <input v-model="editForm.name" placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model.number="editForm.dataScope" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">全部</option>
          <option :value="2">自定义组</option>
          <option :value="3">本组</option>
          <option :value="4">本组及以下</option>
          <option :value="5">仅本人</option>
        </select>
        <select v-model.number="editForm.status" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">正常</option>
          <option :value="0">停用</option>
        </select>
        <input v-model="editForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>

    <div v-if="assignMenusId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="assignMenusId = null">
      <div class="w-full max-w-md space-y-3 rounded-lg bg-card p-6">
        <h2 class="text-lg font-semibold">分配菜单</h2>
        <div class="max-h-64 space-y-1 overflow-y-auto">
          <label v-for="m in menusQuery.data.value ?? []" :key="m.id" class="flex items-center gap-2 text-sm">
            <input v-model="selectedMenus" type="checkbox" :value="m.id" />
            {{ m.name }}<span v-if="m.permission" class="text-muted-foreground">（{{ m.permission }}）</span>
          </label>
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="assignMenusId = null">取消</button>
          <button class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90" @click="assignMenusMut.mutate()">保存</button>
        </div>
      </div>
    </div>

    <div v-if="assignGroupsId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="assignGroupsId = null">
      <div class="w-full max-w-md space-y-3 rounded-lg bg-card p-6">
        <h2 class="text-lg font-semibold">分配组（数据范围）</h2>
        <div class="max-h-64 space-y-1 overflow-y-auto">
          <label v-for="g in groupsQuery.data.value ?? []" :key="g.id" class="flex items-center gap-2 text-sm">
            <input v-model="selectedGroups" type="checkbox" :value="g.id" />
            {{ g.name }}
          </label>
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="assignGroupsId = null">取消</button>
          <button class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90" @click="assignGroupsMut.mutate()">保存</button>
        </div>
      </div>
    </div>
  </div>
</template>
