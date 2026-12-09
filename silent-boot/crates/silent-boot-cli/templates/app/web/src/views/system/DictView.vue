<script setup lang="ts">
import { ref } from 'vue'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { dictApi } from '@/api'
import { ApiError } from '@/api/request'
import { useAuthStore } from '@/stores/auth'
import type { DictDataItem, DictTypeItem } from '@/api/types'

const auth = useAuthStore()
const queryClient = useQueryClient()
const error = ref('')

const typesQuery = useQuery({ queryKey: ['dict-types'], queryFn: () => dictApi.listTypes() })

const selectedType = ref<DictTypeItem | null>(null)
const dataQuery = useQuery({
  queryKey: ['dict-data', selectedType],
  queryFn: () => dictApi.listData(selectedType.value!.dictType),
  enabled: () => selectedType.value !== null,
})

const showCreateType = ref(false)
const typeForm = ref({ name: '', dictType: '', status: 1, remark: '' })
const editingTypeId = ref<string | null>(null)
const editTypeForm = ref({ name: '', status: 1, remark: '' })

const showCreateData = ref(false)
const dataForm = ref({ label: '', value: '', sort: 0, status: 1, remark: '' })
const editingDataId = ref<string | null>(null)
const editDataForm = ref({ label: '', value: '', sort: 0, status: 1, remark: '' })

function showErr(e: unknown) {
  error.value = e instanceof ApiError ? `${e.message}（traceId: ${e.traceId}）` : String(e)
}
function invalidateTypes() {
  queryClient.invalidateQueries({ queryKey: ['dict-types'] })
}
function invalidateData() {
  queryClient.invalidateQueries({ queryKey: ['dict-data'] })
}

const createTypeMut = useMutation({
  mutationFn: () => dictApi.createType(typeForm.value),
  onSuccess: () => {
    showCreateType.value = false
    typeForm.value = { name: '', dictType: '', status: 1, remark: '' }
    invalidateTypes()
  },
  onError: showErr,
})
const updateTypeMut = useMutation({
  mutationFn: () => dictApi.updateType(editingTypeId.value!, editTypeForm.value),
  onSuccess: () => {
    editingTypeId.value = null
    invalidateTypes()
  },
  onError: showErr,
})
const deleteTypeMut = useMutation({
  mutationFn: (id: string) => dictApi.removeType(id),
  onSuccess: (_data, id) => {
    if (selectedType.value?.id === id) selectedType.value = null
    invalidateTypes()
    invalidateData()
  },
  onError: showErr,
})

const createDataMut = useMutation({
  mutationFn: () =>
    dictApi.createData({ dictType: selectedType.value!.dictType, ...dataForm.value }),
  onSuccess: () => {
    showCreateData.value = false
    dataForm.value = { label: '', value: '', sort: 0, status: 1, remark: '' }
    invalidateData()
  },
  onError: showErr,
})
const updateDataMut = useMutation({
  mutationFn: () => dictApi.updateData(editingDataId.value!, editDataForm.value),
  onSuccess: () => {
    editingDataId.value = null
    invalidateData()
  },
  onError: showErr,
})
const deleteDataMut = useMutation({
  mutationFn: (id: string) => dictApi.removeData(id),
  onSuccess: invalidateData,
  onError: showErr,
})

function openEditType(t: DictTypeItem) {
  editingTypeId.value = t.id
  editTypeForm.value = { name: t.name, status: t.status, remark: t.remark ?? '' }
}
function openEditData(d: DictDataItem) {
  editingDataId.value = d.id
  editDataForm.value = { label: d.label, value: d.value, sort: d.sort, status: d.status, remark: d.remark ?? '' }
}
</script>

<template>
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <h1 class="text-2xl font-semibold">字典管理</h1>
      <button
        v-if="auth.hasPerm('system:dict:create')"
        class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
        @click="showCreateType = true"
      >
        新建字典类型
      </button>
    </div>
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    <p class="text-sm text-muted-foreground">字典类型下维护数据项（标签/值），业务下拉框可按类型编码取数。</p>

    <div class="grid gap-4 lg:grid-cols-2">
      <div class="overflow-hidden rounded-lg border bg-card">
        <div class="border-b bg-muted/50 px-4 py-2 text-sm font-medium">字典类型</div>
        <table class="w-full text-sm">
          <thead class="border-b bg-muted/50 text-left text-muted-foreground">
            <tr>
              <th class="px-4 py-2 font-medium">名称</th>
              <th class="px-4 py-2 font-medium">类型编码</th>
              <th class="px-4 py-2 font-medium">状态</th>
              <th class="px-4 py-2 text-right font-medium">操作</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="t in typesQuery.data.value ?? []"
              :key="t.id"
              class="cursor-pointer border-b last:border-0"
              :class="{ 'bg-accent/50': selectedType?.id === t.id }"
              @click="selectedType = t"
            >
              <td class="px-4 py-2">{{ t.name }}</td>
              <td class="px-4 py-2">{{ t.dictType }}</td>
              <td class="px-4 py-2">{{ t.status === 1 ? '正常' : '停用' }}</td>
              <td class="space-x-2 px-4 py-2 text-right" @click.stop>
                <button v-if="auth.hasPerm('system:dict:update')" class="text-primary hover:underline" @click="openEditType(t)">编辑</button>
                <button v-if="auth.hasPerm('system:dict:delete')" class="text-destructive hover:underline" @click="deleteTypeMut.mutate(t.id)">删除</button>
              </td>
            </tr>
            <tr v-if="(typesQuery.data.value?.length ?? 0) === 0">
              <td colspan="4" class="px-4 py-8 text-center text-muted-foreground">暂无数据</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div class="overflow-hidden rounded-lg border bg-card">
        <div class="flex items-center justify-between border-b bg-muted/50 px-4 py-2">
          <span class="text-sm font-medium">
            数据项{{ selectedType ? `（${selectedType.name}）` : '' }}
          </span>
          <button
            v-if="selectedType && auth.hasPerm('system:dict:create')"
            class="h-7 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground hover:bg-primary/90"
            @click="showCreateData = true"
          >
            新建数据项
          </button>
        </div>
        <table class="w-full text-sm">
          <thead class="border-b bg-muted/50 text-left text-muted-foreground">
            <tr>
              <th class="px-4 py-2 font-medium">标签</th>
              <th class="px-4 py-2 font-medium">值</th>
              <th class="px-4 py-2 font-medium">排序</th>
              <th class="px-4 py-2 font-medium">状态</th>
              <th class="px-4 py-2 text-right font-medium">操作</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in dataQuery.data.value ?? []" :key="d.id" class="border-b last:border-0">
              <td class="px-4 py-2">{{ d.label }}</td>
              <td class="px-4 py-2">{{ d.value }}</td>
              <td class="px-4 py-2">{{ d.sort }}</td>
              <td class="px-4 py-2">{{ d.status === 1 ? '正常' : '停用' }}</td>
              <td class="space-x-2 px-4 py-2 text-right">
                <button v-if="auth.hasPerm('system:dict:update')" class="text-primary hover:underline" @click="openEditData(d)">编辑</button>
                <button v-if="auth.hasPerm('system:dict:delete')" class="text-destructive hover:underline" @click="deleteDataMut.mutate(d.id)">删除</button>
              </td>
            </tr>
            <tr v-if="selectedType && (dataQuery.data.value?.length ?? 0) === 0">
              <td colspan="5" class="px-4 py-8 text-center text-muted-foreground">暂无数据项</td>
            </tr>
            <tr v-if="!selectedType">
              <td colspan="5" class="px-4 py-8 text-center text-muted-foreground">请先选择左侧字典类型</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <div v-if="showCreateType" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreateType = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createTypeMut.mutate()">
        <h2 class="text-lg font-semibold">新建字典类型</h2>
        <input v-model="typeForm.name" required placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="typeForm.dictType" required placeholder="类型编码（如 sys_user_sex）" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="typeForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreateType = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingTypeId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingTypeId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateTypeMut.mutate()">
        <h2 class="text-lg font-semibold">编辑字典类型</h2>
        <input v-model="editTypeForm.name" placeholder="名称" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editTypeForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model.number="editTypeForm.status" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">正常</option>
          <option :value="0">停用</option>
        </select>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingTypeId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>

    <div v-if="showCreateData" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="showCreateData = false">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="createDataMut.mutate()">
        <h2 class="text-lg font-semibold">新建数据项</h2>
        <input v-model="dataForm.label" required placeholder="标签" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="dataForm.value" required placeholder="值" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model.number="dataForm.sort" type="number" placeholder="排序" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="dataForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="showCreateData = false">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">创建</button>
        </div>
      </form>
    </div>

    <div v-if="editingDataId" class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" @click.self="editingDataId = null">
      <form class="w-full max-w-md space-y-3 rounded-lg bg-card p-6" @submit.prevent="updateDataMut.mutate()">
        <h2 class="text-lg font-semibold">编辑数据项</h2>
        <input v-model="editDataForm.label" placeholder="标签" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editDataForm.value" placeholder="值" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model.number="editDataForm.sort" type="number" placeholder="排序" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <input v-model="editDataForm.remark" placeholder="备注" class="h-9 w-full rounded-md border bg-background px-3 text-sm" />
        <select v-model.number="editDataForm.status" class="h-9 w-full rounded-md border bg-background px-3 text-sm">
          <option :value="1">正常</option>
          <option :value="0">停用</option>
        </select>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="editingDataId = null">取消</button>
          <button type="submit" class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90">保存</button>
        </div>
      </form>
    </div>
  </div>
</template>
