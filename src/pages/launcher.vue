<script setup lang="ts">
import { onMounted } from 'vue'
import { useLauncherStore } from '~/stores/launcherStore'
import { useAccountsStore } from '~/stores/accountsStore'

const launcherStore = useLauncherStore()
const accountsStore = useAccountsStore()

onMounted(async () => {
  await Promise.all([launcherStore.init(), accountsStore.init()])
})
</script>

<template>
  <div class="flex flex-1 min-h-0 relative z-10 overflow-hidden">
    <!-- Left Panel -->
    <SidebarSidePanel />

    <!-- Main Content -->
    <div class="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
      <HeaderBar />
      <ServerStatus />
      <PlayBar />
    </div>
  </div>
</template>
