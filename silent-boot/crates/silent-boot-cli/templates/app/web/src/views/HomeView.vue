<script setup lang="ts">
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
</script>

<template>
  <div class="space-y-4">
    <h1 class="text-2xl font-semibold">首页</h1>
    <div class="rounded-lg border bg-card p-6">
      <p class="text-sm text-muted-foreground">
        欢迎，{{ auth.user?.nickname || auth.user?.username }}。当前角色：
        {{ auth.user?.roles.join('、') || '无' }}。
      </p>
      <p class="mt-2 text-sm text-muted-foreground">
        权限：{{ auth.user?.perms.length ? auth.user.perms.join('、') : '无（游客）' }}
      </p>
    </div>
  </div>
</template>
