// Larp-Vannum: loading and changing what the Vannum parts of the launcher show. Pages call
// these and redraw through `views`.

import { invoke } from '@tauri-apps/api/core'
import { setNotice } from '../feedback'
import { formatBytes, settingValue } from '../render'
import { state } from '../state'
import { views } from '../views'
import { readPc, type PcRead, type SystemProfile } from './pc'
import type { ExtraBackup, VannumSwitch } from './store-types'

const exe = (): string => state.config?.paths.larpExe ?? ''

function outputSize(): { width: number; height: number } {
  const asked = (state.config?.launch.resolution || settingValue('resolution') || '').match(/^(\d{3,5})x(\d{3,5})$/)
  if (asked) return { width: Number(asked[1]), height: Number(asked[2]) }
  const ratio = window.devicePixelRatio || 1
  return { width: Math.round(window.screen.width * ratio) || 1920, height: Math.round(window.screen.height * ratio) || 1080 }
}

/** This PC as the advice reads it, with the resolution and upscaler set now. */
export function pc(): PcRead | undefined {
  if (state.hardwarePending && !state.hardware) return undefined
  const upscaler = settingValue('upscaler') || 'fsr'
  const mode = settingValue('upscaler_mode') || 'quality'
  return readPc(state.hardware, state.system, { ...outputSize(), upscaler: upscaler === 'default' ? 'fsr' : upscaler, mode: mode === 'default' ? 'quality' : mode })
}

export async function loadSystem(): Promise<void> {
  try {
    state.system = await invoke<SystemProfile>('system_profile')
  } catch {
    state.system = undefined
  }
  views.updateChrome()
  if (state.tab === 'Play') views.renderPane()
}

export async function loadMeasuring(): Promise<void> {
  if (!exe()) return
  try {
    state.measuring = await invoke<boolean>('measure_state', { larpExe: exe() })
    state.measureStarts = await invoke<number>('measure_starts', { larpExe: exe() })
  } catch {
    state.measuring = undefined
  }
}

export async function setMeasuring(on: boolean): Promise<void> {
  try {
    state.measuring = await invoke<boolean>('set_measure', { larpExe: exe(), on })
    if (on) state.measureStarts = 0
    setNotice(on
      ? 'Test run is on: the next game start measures and writes logs/vannum-measure.log.'
      : 'Test run is off: the next start plays normally.')
  } catch (error) {
    setNotice(String(error), true)
  }
}

export async function collectLogs(): Promise<void> {
  state.logsBusy = true
  views.renderPane()
  try {
    state.logsZip = await invoke<string>('collect_logs', { larpExe: exe() })
    setNotice(`Logs collected: ${state.logsZip}. Send that zip in the chat.`)
  } catch (error) {
    setNotice(String(error), true)
  } finally {
    state.logsBusy = false
    views.renderPane()
  }
}

export async function openLogsZip(): Promise<void> {
  if (state.logsZip) await invoke('open_containing', { path: state.logsZip }).catch(error => setNotice(String(error), true))
}

export async function loadExtraBackups(): Promise<void> {
  try {
    state.extraBackups = await invoke<ExtraBackup[]>('list_extra_backups')
  } catch {
    state.extraBackups = []
  }
}

export async function backupNow(): Promise<void> {
  if (state.extraBusy) return
  state.extraBusy = true
  views.renderPane()
  try {
    const made = await invoke<ExtraBackup>('backup_saves_extra', { dataDir: state.config.paths.dataDir })
    setNotice(`Saves backed up to save-backups\\${made.name} (${formatBytes(made.bytes)}).`)
    await loadExtraBackups()
  } catch (error) {
    setNotice(String(error), true)
  } finally {
    state.extraBusy = false
    views.renderPane()
  }
}

export async function restoreExtra(name: string): Promise<void> {
  if (state.extraBusy || state.process?.active) {
    setNotice('Close the game before restoring saves.', true)
    return
  }
  if (!window.confirm(`Put "${name}" back as your saves? Your current saves are backed up automatically first.`)) return
  state.extraBusy = true
  views.renderPane()
  try {
    await invoke('restore_extra_backup', { dataDir: state.config.paths.dataDir, name })
    setNotice(`Restored ${name}. Your previous saves are in the automatic backups below.`)
  } catch (error) {
    setNotice(String(error), true)
  } finally {
    state.extraBusy = false
    views.renderPane()
  }
}

export async function openExtra(name?: string): Promise<void> {
  await invoke('open_extra_backups', { name: name ?? null }).catch(error => setNotice(String(error), true))
}

export async function loadVannumSwitches(): Promise<void> {
  if (!exe()) return
  try {
    state.vannumSwitches = await invoke<VannumSwitch[]>('vannum_switches', { larpExe: exe() })
    state.vannumError = undefined
  } catch (error) {
    state.vannumError = String(error)
  }
}

export async function setVannumSwitch(key: string, value: string): Promise<void> {
  try {
    state.vannumSwitches = await invoke<VannumSwitch[]>('set_vannum_switch', { larpExe: exe(), key, value })
    const s = state.vannumSwitches.find(x => x.key === key)
    const choice = s?.choices.find(c => c[0] === value)?.[1] ?? value
    setNotice(`${s?.label ?? key}: ${choice}. ${state.process?.active ? 'Applies at the next start (F10 > Vannum changes it now).' : 'Applies when you start the game.'}`)
  } catch (error) {
    setNotice(String(error), true)
  }
}

export async function resetVannumSwitches(): Promise<void> {
  if (!window.confirm('Go back to what Vannum recommends for every Vannum switch?')) return
  try {
    state.vannumSwitches = await invoke<VannumSwitch[]>('reset_vannum_switches', { larpExe: exe() })
    setNotice('Vannum switches are back to the recommended values.')
  } catch (error) {
    setNotice(String(error), true)
  }
}
