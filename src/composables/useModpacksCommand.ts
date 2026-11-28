import { invoke } from "@tauri-apps/api/core"
import type { ModpackInfo } from '~/types/modpack'

export function useModpacksCommand() {
  async function listModpacks(): Promise<ModpackInfo[]> {
    try {
      return await invoke<ModpackInfo[]>('list_modpacks')
    } catch (error) {
      console.error('Failed to list modpacks:', error)
    }
    return []
  }

  async function startModpack(modpackName: string): Promise<string> {
    try {
      return await invoke<string>('start_modpack', {
        modpackName,
      })
    } catch (error) {
      console.error('Failed to start modpack:', error)
      throw error
    }
  }

  async function cancelModpack(instanceId: string): Promise<void> {
    await invoke<void>('cancel_modpack', { instanceId })
  }

  async function stopModpack(instanceId: string): Promise<void> {
    try {
      await invoke('stop_modpack', { instanceId })
    } catch (error) {
      console.error('Failed to stop modpack:', error)
      throw error
    }
  }

  async function openModpacksFolder() {
    try {
      await invoke('open_modpacks_folder')
    } catch (error) {
      console.error('Failed to open modpacks folder:', error)
      throw error
    }
  }

  async function openLauncherFolder() {
    try {
      await invoke('open_launcher_folder')
    } catch (error) {
      console.error('Failed to open launcher folder:', error)
      throw error
    }
  }

  return {
    listModpacks,
    startModpack,
    stopModpack,
    cancelModpack,
    openModpacksFolder,
    openLauncherFolder,
  }
}
