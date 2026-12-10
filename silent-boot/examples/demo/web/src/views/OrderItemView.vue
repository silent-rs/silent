<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { api } from '@/api/request'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'

// OrderItem 管理页。由 generate module 生成，之后归应用所有。
const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')
const keyword = ref('')
const page = ref(1)
const pageSize = ref(20)

interface OrderItemItem {
}

const listQuery = useQuery({
  queryKey: ['order_items', keyword, page, pageSize],
  queryFn: () => {
    const qs = new URLSearchParams({ page: String(page.value), pageSize: String(pageSize.value) })
    if (keyword.value) qs.set('keyword', keyword.value)
    return api.get<{ page: number; pageSize: number; total: number; items: OrderItemItem[] }>(`/api/order_items?${qs}`)
  },
})

const showCreate = ref(false)
const form = ref<Record<string, unknown>>({})
const editingId = ref<string | null>(null)
const editForm = ref<Record<string, unknown>>({})

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidate() { queryClient.invalidateQueries({ queryKey: ['order_items'] }) }

const createMut = useMutation({
  mutationFn: () => api.post<OrderItemItem>('/api/order_items', form.value),
  onSuccess: () => { showCreate.value = false; form.value = {}; invalidate() },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () => api.put<OrderItemItem>(`/api/order_items/${editingId.value}`, editForm.value),
  onSuccess: () => { editingId.value = null; invalidate() },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (id: string) => api.delete<null>(`/api/order_items/${id}`),
  onSuccess: invalidate,
  onError: showErr,
})

function openEdit(row: OrderItemItem) {
  editingId.value = String((row as Record<string, unknown>).id)
  editForm.value = { ...row }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">OrderItem管理</h1>
      <button v-if="auth.hasPerm('order_item:create')" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90" @click="showCreate = true">新建</button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <div class="flex gap-2">
      <input v-model="keyword" class="h-9 w-64 rounded-md border bg-background px-3 text-sm" placeholder="搜索" @keyup.enter="page = 1" />
      <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="page = 1">搜索</button>
    </div>
    <div class="overflow-hidden rounded-lg border bg-card">
      <table class="w-full text-sm">
        <thead class="border-b bg-muted/50 text-left text-muted-foreground"><tr>
          <th class="px-4 py-2 text-right font-medium">操作</th>
        </tr></thead>
        <tbody>
          <tr v-for="row in listQuery.data.value?.items ?? []" :key="String((row as Record<string, unknown>).id)" class="border-b last:border-0">
            <td class="space-x-2 px-4 py-2 text-right">
              <button v-if="auth.hasPerm('order_item:update')" class="text-primary hover:underline" @click="openEdit(row)">编辑</button>
              <button v-if="auth.hasPerm('order_item:delete')" class="text-destructive hover:underline" @click="deleteMut.mutate(String((row as Record<string, unknown>).id))">删除</button>
            </td>
          </tr>
          <tr v-if="(listQuery.data.value?.items.length ?? 0) === 0"><td colspan="1" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td></tr>
        </tbody>
      </table>
    </div>
    <div class="flex items-center justify-between text-sm text-muted-foreground">
      <span>共 {{ listQuery.data.value?.total ?? 0 }} 条</span>
      <div class="flex gap-2">
        <button class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40" :disabled="page <= 1" @click="page--">上一页</button>
        <span class="px-2 py-1">第 {{ page }} 页</span>
        <button class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40" :disabled="(listQuery.data.value?.items.length ?? 0) < pageSize" @click="page++">下一页</button>
      </div>
    </div>
    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建OrderItem</h2>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>
    <div v-if="editingId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑OrderItem</h2>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>
  </div>
</template>
