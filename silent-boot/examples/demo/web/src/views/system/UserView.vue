<script setup lang="ts">
import { computed, ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { roleApi, userApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const queryClient = useQueryClient()

const keyword = ref('')
const page = ref(1)
const pageSize = ref(20)
const error = ref('')

const usersQuery = useQuery({
  queryKey: ['users', keyword, page, pageSize],
  queryFn: () => userApi.list(keyword.value || undefined, page.value, pageSize.value),
})
const rolesQuery = useQuery({ queryKey: ['roles'], queryFn: () => roleApi.list() })

const showCreate = ref(false)
const form = ref({ username: '', password: '', nickname: '', email: '', phone: '', status: 1 })
const editingId = ref<string | null>(null)
const editForm = ref({ nickname: '', email: '', phone: '', status: 1 })
const assignUserId = ref<string | null>(null)
const selectedRoles = ref<string[]>([])
const roleKeyword = ref('')

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}

const createMut = useMutation({
  mutationFn: () => userApi.create(form.value),
  onSuccess: () => {
    showCreate.value = false
    form.value = { username: '', password: '', nickname: '', email: '', phone: '', status: 1 }
    queryClient.invalidateQueries({ queryKey: ['users'] })
  },
  onError: showErr,
})

const updateMut = useMutation({
  mutationFn: () => userApi.update(editingId.value!, editForm.value),
  onSuccess: () => {
    editingId.value = null
    queryClient.invalidateQueries({ queryKey: ['users'] })
  },
  onError: showErr,
})

const deleteMut = useMutation({
  mutationFn: (id: string) => userApi.remove(id),
  onSuccess: () => queryClient.invalidateQueries({ queryKey: ['users'] }),
  onError: showErr,
})

const assignMut = useMutation({
  mutationFn: () => userApi.assignRoles(assignUserId.value!, selectedRoles.value),
  onSuccess: () => {
    assignUserId.value = null
    queryClient.invalidateQueries({ queryKey: ['users'] })
  },
  onError: showErr,
})

const resetMut = useMutation({
  mutationFn: (id: string) => userApi.resetPassword(id, '123456'),
  onSuccess: () => queryClient.invalidateQueries({ queryKey: ['users'] }),
  onError: showErr,
})

const logoutMut = useMutation({
  mutationFn: (id: string) => userApi.forceLogout(id),
  onError: showErr,
})

function openEdit(u: { id: string; nickname: string | null; email: string | null; phone: string | null; status: number }) {
  editingId.value = u.id
  editForm.value = {
    nickname: u.nickname ?? '',
    email: u.email ?? '',
    phone: u.phone ?? '',
    status: u.status,
  }
}

async function openAssign(id: string) {
  assignUserId.value = id
  roleKeyword.value = ''
  try {
    const detail = await userApi.get(id)
    selectedRoles.value = [...(detail.roleCodes ?? [])]
  } catch (e) {
    showErr(e)
    selectedRoles.value = []
  }
}

const filteredRoles = computed(() => {
  const kw = roleKeyword.value.trim().toLowerCase()
  const all = rolesQuery.data.value ?? []
  if (!kw) return all
  return all.filter(
    (r) => r.name.toLowerCase().includes(kw) || r.code.toLowerCase().includes(kw),
  )
})
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">用户管理</h1>
      <button
        v-if="auth.hasPerm('system:user:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreate = true"
      >
        新建用户
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>

    <div class="flex gap-2">
      <input
        v-model="keyword"
        class="h-9 w-64 rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
        placeholder="搜索用户名/昵称/邮箱"
        @keyup.enter="page = 1"
      />
      <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="page = 1">搜索</button>
    </div>

    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground">
          <tr>
            <th class="px-4 py-2 font-medium">用户名</th>
            <th class="px-4 py-2 font-medium">昵称</th>
            <th class="px-4 py-2 font-medium">邮箱</th>
            <th class="px-4 py-2 font-medium">状态</th>
            <th class="px-4 py-2 font-medium">最后登录</th>
            <th class="px-4 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="u in usersQuery.data.value?.items ?? []" :key="u.id" class="border-b last:border-0">
            <td class="px-4 py-2">{{ u.username }}</td>
            <td class="px-4 py-2">{{ u.nickname || '-' }}</td>
            <td class="px-4 py-2">{{ u.email || '-' }}</td>
            <td class="px-4 py-2">{{ u.status === 1 ? '正常' : '停用' }}</td>
            <td class="px-4 py-2">{{ u.lastLoginAt ?? '-' }}</td>
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('system:user:update')" class="text-primary hover:underline" @click="openEdit(u)">编辑</button>
              <button v-if="auth.hasPerm('system:user:assign')" class="text-primary hover:underline" @click="openAssign(u.id)">分配角色</button>
              <button v-if="auth.hasPerm('system:user:reset-password')" class="text-primary hover:underline" @click="resetMut.mutate(u.id)">重置密码</button>
              <button v-if="auth.hasPerm('system:user:force-logout')" class="text-primary hover:underline" @click="logoutMut.mutate(u.id)">强制下线</button>
              <button v-if="auth.hasPerm('system:user:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(u.id)">删除</button>
            </td>
          </tr>
          <tr v-if="(usersQuery.data.value?.items.length ?? 0) === 0">
            <td colspan="6" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="flex items-center justify-between text-sm text-muted-foreground">
      <span>共 {{ usersQuery.data.value?.total ?? 0 }} 条</span>
      <div class="flex gap-2">
        <button class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40" :disabled="page <= 1" @click="page--">上一页</button>
        <span class="px-2 py-1">第 {{ page }} 页</span>
        <button
          class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40"
          :disabled="(usersQuery.data.value?.items.length ?? 0) < pageSize"
          @click="page++"
        >
          下一页
        </button>
      </div>
    </div>

    <!-- 新建用户 -->
    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建用户</h2>
        <input v-model="form.username" required placeholder="用户名" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.password" required type="password" placeholder="密码（至少 6 位）" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.nickname" placeholder="昵称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.email" type="email" placeholder="邮箱" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="form.phone" placeholder="手机号" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <!-- 编辑用户 -->
    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑用户</h2>
        <input v-model="editForm.nickname" placeholder="昵称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editForm.email" type="email" placeholder="邮箱" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editForm.phone" placeholder="手机号" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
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

    <!-- 分配角色 -->
    <div v-if="assignUserId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="assignUserId = null">
      <div class="w-full max-w-md space-y-3 rounded-lg bg-card p-6">
        <h2 class="text-lg font-semibold">分配角色</h2>
        <input
          v-model="roleKeyword"
          placeholder="搜索角色名/编码"
          class="h-9 w-full rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
        />
        <p class="text-xs text-muted-foreground">已选 {{ selectedRoles.length }} 项。</p>
        <div class="max-h-64 space-y-1 overflow-y-auto">
          <label v-for="r in filteredRoles" :key="r.id" class="flex items-center gap-2 text-sm">
            <input v-model="selectedRoles" type="checkbox" :value="r.code" />
            {{ r.name }}（{{ r.code }}）
          </label>
          <p v-if="filteredRoles.length === 0" class="py-4 text-center text-sm text-muted-foreground">暂无角色</p>
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="assignUserId = null">取消</button>
          <button class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90" @click="assignMut.mutate()">保存</button>
        </div>
      </div>
    </div>
  </div>
</template>
