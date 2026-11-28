<script setup lang="ts">
import { useLauncherStore } from '~/stores/launcherStore'
import { splashPhrases } from '~/data/splashPhrases'

const launcherStore = useLauncherStore()
const videoRef = useTemplateRef<HTMLVideoElement>('bg-video')

function randomSplash(exclude?: string): string {
  const pool = exclude ? splashPhrases.filter(p => p !== exclude) : splashPhrases
  return pool[Math.floor(Math.random() * pool.length)] ?? exclude ?? 'Bienvenue sur Miratopia !'
}

const currentSplash = ref(randomSplash())

watch(() => launcherStore.selectedPack, () => {
  currentSplash.value = randomSplash(currentSplash.value)
})

const playlist = [
  '/videos/video-test.mp4',
  '/videos/Pyramid.mp4',
  '/videos/Frelheim.mp4',
  '/videos/Tour_ensorceleur.mp4',
]

let currentIndex = 0
let generation = 0
let disposed = false
let objectUrl: string | null = null
let loadingController: AbortController | null = null
const failedVideos = new Set<number>()

function nextVideo(): void {
  for (let offset = 1; offset <= playlist.length; offset++) {
    const index = (currentIndex + offset) % playlist.length
    if (!failedVideos.has(index)) {
      currentIndex = index
      void playCurrentVideo()
      return
    }
  }
}

function failCurrentVideo(message: string): void {
  if (disposed || failedVideos.has(currentIndex)) return
  console.warn(`Impossible de lire le fond vidéo ${playlist[currentIndex]} : ${message}`)
  failedVideos.add(currentIndex)
  nextVideo()
}

function onVideoError(): void {
  const error = videoRef.value?.error
  if (error) failCurrentVideo(error.message || `Erreur média ${error.code}`)
}

async function playCurrentVideo(): Promise<void> {
  const video = videoRef.value
  if (!video || disposed) return
  const request = ++generation
  loadingController?.abort()
  const controller = new AbortController()
  loadingController = controller
  let nextObjectUrl: string | null = null

  try {
    let source = playlist[currentIndex]!
    // WebKitGTK sait récupérer les assets Tauri, mais son pipeline média ne lit
    // pas le schéma tauri://. Le Blob conserve le MP4 sans changer les codecs.
    // WebView2 (Windows, https://tauri.localhost) garde le chargement direct.
    if (window.location.protocol === 'tauri:') {
      const response = await fetch(source, { signal: controller.signal })
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      nextObjectUrl = URL.createObjectURL(await response.blob())
      source = nextObjectUrl
    }
    if (disposed || request !== generation) {
      if (nextObjectUrl) URL.revokeObjectURL(nextObjectUrl)
      return
    }

    const previousObjectUrl = objectUrl
    objectUrl = nextObjectUrl
    video.muted = true
    video.defaultMuted = true
    video.src = source
    video.load()
    if (previousObjectUrl) URL.revokeObjectURL(previousObjectUrl)
    await video.play()
  } catch (error) {
    if (disposed || request !== generation || controller.signal.aborted) return
    failCurrentVideo(error instanceof Error ? error.message : String(error))
  }
}

onMounted(() => { void playCurrentVideo() })

onBeforeUnmount(() => {
  disposed = true
  generation++
  loadingController?.abort()
  const video = videoRef.value
  if (video) {
    video.pause()
    video.removeAttribute('src')
    video.load()
  }
  if (objectUrl) URL.revokeObjectURL(objectUrl)
})
</script>

<template>
  <div class="relative flex-1 min-h-0 flex items-center justify-center overflow-hidden">
    <video
      ref="bg-video"
      muted
      playsinline
      autoplay
      preload="auto"
      aria-hidden="true"
      class="absolute inset-0 w-full h-full object-cover scale-125"
      @ended="nextVideo"
      @error="onVideoError"
    />

    <div class="absolute inset-0 bg-black/60" />

    <div class="relative z-10 text-center">
      <img
        src="/full-logo.webp"
        alt="Miratopia"
        class="h-20 object-contain mx-auto"
      />
      <p
        class="absolute -right-28 -top-3 text-primary-300 font-bold minecraft-text splash-text max-w-[380px] text-center leading-tight"
        style="font-family: 'Minecraft', 'MinecraftRegular', monospace;"
      >
        {{ currentSplash }}
      </p>
    </div>
  </div>
</template>

<style scoped>
@font-face {
  font-family: 'Minecraft';
  src: url('/fonts/Minecraft.otf') format('opentype');
  font-display: swap;
}

@keyframes splash {
  0%, 100% { transform: rotate(14deg) scale(1); }
  50% { transform: rotate(14deg) scale(1.15); }
}

.splash-text {
  transform-origin: center;
  animation: splash 1.5s ease-in-out infinite;
}

.minecraft-text {
  text-shadow:
    2px 2px 0 #000,
    -1px -1px 0 #000,
    1px -1px 0 #000,
    -1px 1px 0 #000,
    1px 1px 0 #000,
    2px 0 0 #000,
    0 2px 0 #000,
    -1px 0 0 #000,
    0 -1px 0 #000;
}
</style>
