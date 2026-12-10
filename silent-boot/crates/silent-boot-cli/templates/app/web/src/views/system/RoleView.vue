<script setup lang="ts">
import { computed, ref } from 'vue'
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
const menuKeyword = ref('')
const groupKeyword = ref('')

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

// 打开分配弹窗时拉角色详情回显已选（菜单 ID / 组 ID）。
async function openAssignMenus(id: string) {
  assignMenusId.value = id
  menuKeyword.value = ''
  try {
    const detail = await roleApi.get(id)
    selectedMenus.value = [...detail.menuIds]
  } catch (e) {
    showErr(e)
    selectedMenus.value = []
  }
}
async function openAssignGroups(id: string) {
  assignGroupsId.value = id
  groupKeyword.value = ''
  try {
    const detail = await roleApi.get(id)
    selectedGroups.value = [...detail.groupIds]
  } catch (e) {
    showErr(e)
    selectedGroups.value = []
  }
}

// 菜单树（按 parentId 组树，关键字过滤时保留命中节点的祖先链）。
interface MenuTreeNode {
  id: string
  name: string
  permission: string | null
  menuType: string
  children: MenuTreeNode[]
}
const menuTree = computed<MenuTreeNode[]>(() => {
  const all = menusQuery.data.value ?? []
  const byId = new Map<string, MenuTreeNode>()
  for (const m of all) {
    byId.set(m.id, { id: m.id, name: m.name, permission: m.permission, menuType: m.menuType, children: [] })
  }
  const roots: MenuTreeNode[] = []
  for (const m of all) {
    const node = byId.get(m.id)!
    if (m.parentId && byId.has(m.parentId)) {
      byId.get(m.parentId)!.children.push(node)
    } else {
      roots.push(node)
    }
  }
  const kw = menuKeyword.value.trim().toLowerCase()
  if (!kw) return roots
  const filter = (nodes: MenuTreeNode[]): MenuTreeNode[] =>
    nodes
      .map((n) => ({ ...n, children: filter(n.children) }))
      .filter(
        (n) =>
          n.name.toLowerCase().includes(kw) ||
          (n.permission ?? '').toLowerCase().includes(kw) ||
          n.children.length > 0,
      )
  return filter(roots)
})

// 组树（同样按 parentId 组树 + 关键字过滤）。
interface GroupTreeNode {
  id: string
  name: string
  children: GroupTreeNode[]
}
const groupTree = computed<GroupTreeNode[]>(() => {
  const all = groupsQuery.data.value ?? []
  const byId = new Map<string, GroupTreeNode>()
  for (const g of all) {
    byId.set(g.id, { id: g.id, name: g.name, children: [] })
  }
  const roots: GroupTreeNode[] = []
  for (const g of all) {
    const node = byId.get(g.id)!
    if (g.parentId && byId.has(g.parentId)) {
      byId.get(g.parentId)!.children.push(node)
    } else {
      roots.push(node)
    }
  }
  const kw = groupKeyword.value.trim().toLowerCase()
  if (!kw) return roots
  const filter = (nodes: GroupTreeNode[]): GroupTreeNode[] =>
    nodes
      .map((n) => ({ ...n, children: filter(n.children) }))
      .filter((n) => n.name.toLowerCase().includes(kw) || n.children.length > 0)
  return filter(roots)
})

// 父子联动：勾选父节点时连带子孙；取消父节点时连带子孙一起取消。
function toggleMenu(node: MenuTreeNode, checked: boolean) {
  const ids: string[] = []
  const collect = (n: MenuTreeNode) => {
    ids.push(n.id)
    n.children.forEach(collect)
  }
  collect(node)
  if (checked) {
    selectedMenus.value = Array.from(new Set([...selectedMenus.value, ...ids]))
  } else {
    selectedMenus.value = selectedMenus.value.filter((id) => !ids.includes(id))
  }
}
function toggleGroup(node: GroupTreeNode, checked: boolean) {
  const ids: string[] = []
  const collect = (n: GroupTreeNode) => {
    ids.push(n.id)
    n.children.forEach(collect)
  }
  collect(node)
  if (checked) {
    selectedGroups.value = Array.from(new Set([...selectedGroups.value, ...ids]))
  } else {
    selectedGroups.value = selectedGroups.value.filter((id) => !ids.includes(id))
  }
}
function isMenuChecked(id: string) {
  return selectedMenus.value.includes(id)
}
function isGroupChecked(id: string) {
  return selectedGroups.value.includes(id)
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
              <button v-if="auth.hasPerm('system:role:assign')" class="text-primary hover:underline" @click="openAssignMenus(r.id)">分配菜单</button>
              <button v-if="auth.hasPerm('system:role:assign')" class="text-primary hover:underline" @click="openAssignGroups(r.id)">分配组</button>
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
        <input
          v-model="menuKeyword"
          placeholder="搜索菜单名/权限码"
          class="h-9 w-full rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
        />
        <p class="text-xs text-muted-foreground">已选 {{ selectedMenus.length }} 项。勾选父级会连带子级，取消同理。</p>
        <div class="max-h-64 space-y-1 overflow-y-auto">
          <template v-for="node in menuTree" :key="node.id">
            <label class="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                :checked="isMenuChecked(node.id)"
                @change="toggleMenu(node, ($event.target as HTMLInputElement).checked)"
              />
              {{ node.name }}<span v-if="node.permission" class="text-muted-foreground">（{{ node.permission }}）</span>
            </label>
            <div v-if="node.children.length" class="ml-5 space-y-1 border-l pl-3">
              <template v-for="child in node.children" :key="child.id">
                <label class="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    :checked="isMenuChecked(child.id)"
                    @change="toggleMenu(child, ($event.target as HTMLInputElement).checked)"
                  />
                  {{ child.name }}<span v-if="child.permission" class="text-muted-foreground">（{{ child.permission }}）</span>
                </label>
                <div v-if="child.children.length" class="ml-5 space-y-1 border-l pl-3">
                  <label v-for="grand in child.children" :key="grand.id" class="flex items-center gap-2 text-sm">
                    <input
                      type="checkbox"
                      :checked="isMenuChecked(grand.id)"
                      @change="toggleMenu(grand, ($event.target as HTMLInputElement).checked)"
                    />
                    {{ grand.name }}<span v-if="grand.permission" class="text-muted-foreground">（{{ grand.permission }}）</span>
                  </label>
                </div>
              </template>
            </div>
          </template>
          <p v-if="menuTree.length === 0" class="py-4 text-center text-sm text-muted-foreground">暂无菜单</p>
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
        <input
          v-model="groupKeyword"
          placeholder="搜索组名"
          class="h-9 w-full rounded-md border bg-background px-3 text-sm outline-none focus:ring-2 focus:ring-ring"
        />
        <p class="text-xs text-muted-foreground">已选 {{ selectedGroups.length }} 项。勾选父级会连带子级，取消同理。</p>
        <div class="max-h-64 space-y-1 overflow-y-auto">
          <template v-for="node in groupTree" :key="node.id">
            <label class="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                :checked="isGroupChecked(node.id)"
                @change="toggleGroup(node, ($event.target as HTMLInputElement).checked)"
              />
              {{ node.name }}
            </label>
            <div v-if="node.children.length" class="ml-5 space-y-1 border-l pl-3">
              <template v-for="child in node.children" :key="child.id">
                <label class="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    :checked="isGroupChecked(child.id)"
                    @change="toggleGroup(child, ($event.target as HTMLInputElement).checked)"
                  />
                  {{ child.name }}
                </label>
                <div v-if="child.children.length" class="ml-5 space-y-1 border-l pl-3">
                  <label v-for="grand in child.children" :key="grand.id" class="flex items-center gap-2 text-sm">
                    <input
                      type="checkbox"
                      :checked="isGroupChecked(grand.id)"
                      @change="toggleGroup(grand, ($event.target as HTMLInputElement).checked)"
                    />
                    {{ grand.name }}
                  </label>
                </div>
              </template>
            </div>
          </template>
          <p v-if="groupTree.length === 0" class="py-4 text-center text-sm text-muted-foreground">暂无组</p>
        </div>
        <div class="flex justify-end gap-2 pt-2">
          <button class="h-9 rounded-md border px-4 text-sm hover:bg-accent" @click="assignGroupsId = null">取消</button>
          <button class="h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90" @click="assignGroupsMut.mutate()">保存</button>
        </div>
      </div>
    </div>
  </div>
</template>
