<script setup lang="ts">
import { computed, ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { dataApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'
import type { DataTable } from '@/api/types'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const tablesQuery = useQuery({ queryKey: ['data-tables'], queryFn: () => dataApi.tables() })
const selectedTable = ref<DataTable | null>(null)
const page = ref(1)
const pageSize = ref(20)

const rowsQuery = useQuery({
  queryKey: ['data-rows', selectedTable, page, pageSize],
  queryFn: () => dataApi.rows(selectedTable.value!.name, page.value, pageSize.value),
  enabled: () => selectedTable.value !== null,
})

const showCreate = ref(false)
const createForm = ref<Record<string, string>>({})
const editingPk = ref<string | null>(null)
const editForm = ref<Record<string, string>>({})

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidateRows() {
  queryClient.invalidateQueries({ queryKey: ['data-rows'] })
}

const createMut = useMutation({
  mutationFn: () => dataApi.create(selectedTable.value!.name, { ...createForm.value }),
  onSuccess: () => {
    showCreate.value = false
    createForm.value = {}
    invalidateRows()
  },
  onError: showErr,
})
const updateMut = useMutation({
  mutationFn: () =>
    dataApi.update(selectedTable.value!.name, editingPk.value!, { ...editForm.value }),
  onSuccess: () => {
    editingPk.value = null
    invalidateRows()
  },
  onError: showErr,
})
const deleteMut = useMutation({
  mutationFn: (pk: string) => dataApi.remove(selectedTable.value!.name, pk),
  onSuccess: invalidateRows,
  onError: showErr,
})

const pkColumns = computed(() => selectedTable.value?.primaryKey ?? [])
const writableColumns = computed(() =>
  (selectedTable.value?.columns ?? []).filter((c) => !c.serverManaged),
)
const hasPk = computed(() => pkColumns.value.length > 0)

function pkOf(row: Record<string, unknown>): string {
  if (pkColumns.value.length === 1) {
    return String(row[pkColumns.value[0]] ?? '')
  }
  const obj: Record<string, unknown> = {}
  for (const c of pkColumns.value) obj[c] = row[c]
  return JSON.stringify(obj)
}

function openCreate() {
  createForm.value = {}
  for (const c of writableColumns.value) createForm.value[c.name] = ''
  showCreate.value = true
}

function openEdit(row: Record<string, unknown>) {
  editingPk.value = pkOf(row)
  editForm.value = {}
  for (const c of writableColumns.value) {
    const v = row[c.name]
    editForm.value[c.name] = v === null || v === undefined ? '' : String(v)
  }
}

function selectTable(t: DataTable) {
  selectedTable.value = t
  page.value = 1
}

function displayValue(v: unknown): string {
  if (v === null || v === undefined) return '-'
  if (typeof v === 'object') return JSON.stringify(v)
  return String(v)
}
</script>

<template>
  <div class="space-y-4">
    <h1 class="text-2xl font-semibold">数据管理</h1>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">
      按数据库结构直接管理业务表数据（系统表已排除，有专用管理页）。有软删除列的表删除时只写删除时间。
    </p>

    <div class="grid gap-4 lg:grid-cols-[280px_1fr]">
      <div class="overflow-hidden rounded-lg border bg-card">
        <div class="border-b bg-muted/50 px-4 py-2 text-sm font-medium">业务表</div>
        <div class="max-h-[60vh] overflow-y-auto">
          <button
            v-for="t in tablesQuery.data.value ?? []"
            :key="t.name"
            class="flex w-full items-center justify-between px-4 py-2 text-left text-sm hover:bg-accent"
            :class="{ 'bg-accent/60 font-medium': selectedTable?.name === t.name }"
            @click="selectTable(t)"
          >
            <span>
              {{ t.label }}
              <span v-if="t.label !== t.name" class="text-xs text-muted-foreground">（{{ t.name }}）</span>
            </span>
            <span class="text-xs text-muted-foreground">
              {{ t.primaryKey.length ? t.primaryKey.join(', ') : '无主键' }}
            </span>
          </button>
          <p v-if="(tablesQuery.data.value?.length ?? 0) === 0" class="px-4 py-8 text-center text-sm text-muted-foreground">
            暂无业务表
          </p>
        </div>
      </div>

      <div class="overflow-hidden rounded-lg border bg-card">
        <div class="flex items-center justify-between border-b bg-muted/50 px-4 py-2">
          <span class="text-sm font-medium">
            {{ selectedTable ? selectedTable.label : '请选择左侧表' }}
            <span v-if="selectedTable && selectedTable.label !== selectedTable.name" class="text-xs font-normal text-muted-foreground">
              （{{ selectedTable.name }}）
            </span>
          </span>
          <button
            v-if="selectedTable && hasPk && auth.hasPerm('system:data:create')"
            class="h-7 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground hover:bg-primary/90"
            @click="openCreate"
          >
            新建行
          </button>
        </div>
        <div v-if="selectedTable" class="overflow-x-auto">
          <table class="w-full text-sm">
            <thead class="border-b bg-muted/50 text-left text-muted-foreground">
              <tr>
                <th v-for="c in selectedTable.columns" :key="c.name" class="px-4 py-2 font-medium whitespace-nowrap">
                  {{ c.label }}
                  <span v-if="c.label !== c.name" class="text-xs font-normal text-muted-foreground">（{{ c.name }}）</span>
                </th>
                <th class="px-4 py-2 text-right font-medium">操作</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(row, i) in rowsQuery.data.value?.items ?? []" :key="i" class="border-b last:border-0">
                <td
                  v-for="c in selectedTable.columns"
                  :key="c.name"
                  class="max-w-[240px] truncate px-4 py-2"
                  :title="displayValue(row[c.name])"
                >
                  {{ displayValue(row[c.name]) }}
                </td>
                <td class="space-x-2 px-4 py-2 text-right whitespace-nowrap">
                  <template v-if="hasPk">
                    <button
                      v-if="auth.hasPerm('system:data:update')"
                      class="text-primary hover:underline"
                      @click="openEdit(row)"
                    >
                      编辑
                    </button>
                    <button
                      v-if="auth.hasPerm('system:data:delete')"
                      class="text-destructive hover:underline"
                      @click="deleteMut.mutate(pkOf(row))"
                    >
                      删除
                    </button>
                  </template>
                </td>
              </tr>
              <tr v-if="(rowsQuery.data.value?.items.length ?? 0) === 0">
                <td :colspan="selectedTable.columns.length + 1" class="px-4 py-8 text-center text-muted-foreground">
                  暂无数据
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <p v-else class="px-4 py-8 text-center text-sm text-muted-foreground">请先选择左侧业务表</p>
        <div v-if="selectedTable" class="flex items-center justify-between border-t px-4 py-2 text-sm text-muted-foreground">
          <span>共 {{ rowsQuery.data.value?.total ?? 0 }} 条</span>
          <div class="flex gap-2">
            <button class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40" :disabled="page <= 1" @click="page--">上一页</button>
            <span class="px-2 py-1">第 {{ page }} 页</span>
            <button
              class="rounded-md border px-3 py-1 hover:bg-accent disabled:opacity-40"
              :disabled="(rowsQuery.data.value?.items.length ?? 0) < pageSize"
              @click="page++"
            >
              下一页
            </button>
          </div>
        </div>
      </div>
    </div>

    <div v-if="showCreate" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreate = false">
      <form class="max-h-[85vh] w-full max-w-lg space-y-3 overflow-y-auto rounded-lg bg-card p-6" @submit.prevent="createMut.mutate()">
        <h2 class="text-lg font-semibold">新建行（{{ selectedTable?.label }}）</h2>
        <div v-for="c in writableColumns" :key="c.name" class="space-y-1">
          <label class="text-xs text-muted-foreground">
            {{ c.label }}（{{ c.name }}，{{ c.columnType }}）{{ c.notNull ? ' *' : '' }}
          </label>
          <input
            v-model="createForm[c.name]"
            :required="c.notNull && !c.primaryKey"
            class="h-9 w-full rounded-md border bg-background px-3 text-sm"
          />
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreate = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingPk" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingPk = null">
      <form class="max-h-[85vh] w-full max-w-lg space-y-3 overflow-y-auto rounded-lg bg-card p-6" @submit.prevent="updateMut.mutate()">
        <h2 class="text-lg font-semibold">编辑行（{{ selectedTable?.label }}）</h2>
        <div v-for="c in writableColumns" :key="c.name" class="space-y-1">
          <label class="text-xs text-muted-foreground">
            {{ c.label }}（{{ c.name }}，{{ c.columnType }}）{{ c.primaryKey ? '（主键，不可改）' : '' }}
          </label>
          <input
            v-model="editForm[c.name]"
            :disabled="c.primaryKey"
            class="h-9 w-full rounded-md border bg-background px-3 text-sm disabled:opacity-50"
          />
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingPk = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>
  </div>
</template>
