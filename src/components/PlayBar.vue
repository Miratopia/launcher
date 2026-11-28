<script setup lang="ts">
import { Play, Square, Eye, LogIn, X } from 'lucide-vue-next'
import { useLauncherStore } from '~/stores/launcherStore'
import { useAccountsStore } from '~/stores/accountsStore'
import { useDownloadStore } from '~/stores/downloadStore'
import { useLaunchStore } from '~/stores/launchStore'
import { LaunchStatus } from '~/types/lighty-events'

const store = useLauncherStore()
const accountsStore = useAccountsStore()
const downloadStore = useDownloadStore()
const launchStore = useLaunchStore()

const hasAccount = computed(() => !!accountsStore.activeAccount)

const downloadProgress = computed(() => {
  if (!store.selectedPack) return null
  const packProgress = downloadStore.getStatusByInstance(store.selectedPack)
  if (packProgress) return packProgress
  if (store.launching) return downloadStore.getStatusByInstance('')
  return null
})

const isRunning = computed(() => {
  if (!store.selectedPack) return false
  return launchStore.isRunning(store.selectedPack)
})

const launchStatus = computed(() => {
  if (!store.selectedPack) return null
  return launchStore.currentStatus.get(store.selectedPack) ?? null
})

const initPhase = computed(() => {
  if (!store.launching) return null
  for (const status of launchStore.currentStatus.values()) {
    if (status.status === LaunchStatus.Initializing) return status
  }
  return null
})

const isInitializing = computed(() =>
  store.launching && !downloadProgress.value && !launchStatus.value
)

const statusText = computed(() => {
  if (store.cancelling) return 'Annulation en cours...'
  if (store.launchError) return 'Échec du lancement'
  if (!store.launching && store.launchMessage) return store.launchMessage
  if (downloadProgress.value) {
    const pct = Math.round(downloadProgress.value.percentage)
    return `${downloadProgress.value.message} (${pct}%)`
  }
  if (launchStatus.value) {
    switch (launchStatus.value.status) {
      case LaunchStatus.Installing: return 'Installation en cours...'
      case LaunchStatus.Downloading: return 'Téléchargement...'
      case LaunchStatus.Launched: return 'Lancement...'
      case LaunchStatus.Running: return 'En cours d\'exécution'
      case LaunchStatus.Exited: return launchStatus.value.phase || 'Terminé'
      case LaunchStatus.Failed: return 'Échec du lancement'
      default: return ''
    }
  }
  if (isInitializing.value) {
    return initPhase.value?.phase ?? 'Vérification des fichiers...'
  }
  if (!hasAccount.value) return 'Connectez-vous pour commencer à jouer.'
  return 'Prêt à jouer'
})

const isBusy = computed(() =>
  store.launching || store.cancelling || !!downloadProgress.value ||
  (!!launchStatus.value && ![LaunchStatus.Exited, LaunchStatus.Failed].includes(launchStatus.value.status))
)

async function handleStop(): Promise<void> {
  await store.cancelLaunch()
}
</script>

<template>
  <div class="shrink-0 p-4 lg:p-6">
    <div
      class="backdrop-blur-sm rounded-2xl border border-white/5 p-4 flex flex-col gap-3"
      style="background-color: rgba(255, 255, 255, 0.02)"
    >
      <div class="flex items-center gap-4">
        <div class="flex-1 min-w-0">
          <div class="flex items-center gap-2">
            <p class="text-white/90 font-medium truncate">
              {{ store.selectedModpack?.name || 'Aucun modpack' }}
            </p>
            <button
              v-if="store.selectedPack"
              type="button"
              class="shrink-0 flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/5 hover:bg-white/10 border border-white/10 hover:border-white/20 text-white/40 hover:text-white/80 text-xs transition-all"
              title="Voir tous les mods"
              @click="store.openAllModsViewer(store.selectedPack)"
            >
              <Eye :size="12" />
              Mods
            </button>
          </div>
          <p class="text-white/30 text-sm">
            {{ statusText }}
          </p>
        </div>

        <button
          v-if="isRunning"
          class="px-8 py-4 bg-red-500/20 hover:bg-red-500/30 border border-red-500/30 rounded-xl font-bold text-lg text-red-400 flex items-center gap-3 transition-all"
          @click="handleStop"
          :disabled="store.cancelling"
        >
          <Square :size="20" fill="currentColor" />
          {{ store.cancelling ? 'Arrêt...' : 'Arrêter' }}
        </button>
        <button
          v-else-if="isBusy"
          type="button"
          class="shrink-0 px-5 py-4 rounded-xl border border-amber-500/30 bg-amber-500/10 text-amber-300 hover:bg-amber-500/20 disabled:opacity-50 disabled:cursor-wait flex items-center gap-2 transition-colors"
          :disabled="store.cancelling"
          @click="store.cancelLaunch()"
        >
          <span v-if="store.cancelling" class="w-4 h-4 border-2 border-amber-300/30 border-t-amber-300 rounded-full animate-spin" />
          <X v-else :size="18" />
          {{ store.cancelling ? 'Annulation...' : 'Annuler' }}
        </button>
        <button
          v-else-if="!hasAccount"
          class="btn-play"
          @click="store.openSettings('accounts')"
        >
          <LogIn :size="20" />
          Se connecter
        </button>
        <button
          v-else
          :disabled="isBusy || !store.selectedPack"
          :class="isBusy ? 'btn-play-loading' : 'btn-play'"
          @click="store.launchGame()"
        >
          <template v-if="isBusy">
            <div class="w-5 h-5 border-2 border-white/20 border-t-white/60 rounded-full animate-spin" />
            Lancement...
          </template>
          <template v-else>
            <Play :size="20" fill="currentColor" />
            Jouer
          </template>
        </button>
      </div>

      <p v-if="store.launchError" role="alert" class="text-sm text-red-300 break-words max-h-16 overflow-y-auto">
        {{ store.launchError }}
      </p>

      <!-- Indeterminate progress bar during initialization -->
      <div v-if="isInitializing" class="w-full">
        <div class="h-1.5 bg-white/5 rounded-full overflow-hidden">
          <div class="h-full w-1/3 bg-gradient-to-r from-transparent via-amber-500/60 to-transparent rounded-full animate-indeterminate" />
        </div>
      </div>

      <!-- Download progress bar -->
      <div v-else-if="downloadProgress" class="w-full">
        <div class="h-1.5 bg-white/5 rounded-full overflow-hidden">
          <div
            class="h-full bg-gradient-to-r from-amber-500 to-orange-500 rounded-full transition-all duration-300"
            :style="{ width: `${downloadProgress.percentage}%` }"
          />
        </div>
      </div>
    </div>
  </div>
</template>
