// Browser preview of the launcher with a fake backend. Not shipped: `vite preview/`.
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import defs from './defs.json'
import switches from './switches.json'

const launch = {
  console: 'series-x', resolution: '1920x1080', skipIntro: true, streamBudget: null, cardBudget: null, keptMipsMb: null,
  ultimateEdition: false, viceCityPack: false, dlssPreset: 'auto', dlssInt8: 'auto', rt: 'auto', mipBias: null,
  subrenderWorkers: 0, lazyPipelines: false, prepareMode: 'balanced', perfOverlay: true, hidePipelineBanner: false,
  autoMinimize: false, gameLanguage: 'auto', ultrawide: false, disableNativeMods: false, allowTearing: false, vsync: false,
  asyncCompute: true, weatherFix: true, rainFix: true, gpuCrashDiagnostics: false, dsInput: 'auto', dsTriggers: true,
  dsTriggerStrength: 'strong', dsLightbar: 'auto', dsHaptics: true, dstorageCacheGb: null, useMfgUnlocker: false, mfgUnlocker: '',
}
const paths = {
  gameDir: 'C:\\Games\\Grand Theft Auto VI\\game', larpExe: 'C:\\Vannum\\vodka.exe', dataDir: 'C:\\Vannum\\data',
  cacheDir: 'C:\\Vannum\\cache', bindings: 'C:\\Vannum\\bindings.ini', shaderReplace: '', modsDir: '',
}
const config = {
  rememberWindowState: true, paths, launch, activeProfile: 'Default',
  profiles: { Default: { launch, settings: {} } }, theme: { preset: 'vannum', colors: {} }, language: 'en',
}
const platform = {
  updateMode: 'manual', archive: 'zip', profile: false, agility: true, shortcut: true, requiredChecks: [], actions: [],
  runtimeDir: 'C:\\Vannum\\runtimes', core: 'vodka.exe', shaderDir: 'C:\\Vannum\\shader-replace', dataDir: paths.dataDir,
  cacheDir: paths.cacheDir, logs: 'C:\\Vannum\\logs', runnerChoices: [], defaultPins: {}, pickers: [], prefixes: null,
  importPath: null, keyHints: [], messages: [],
}
const params = new URLSearchParams(location.search)
const hardware = {
  arch: params.get('arch') ?? 'rdna2', gpu: params.get('gpu') ?? 'AMD Radeon RX 6650 XT', vendorId: 0x1002,
  vramBytes: Number(params.get('vram') ?? 8) * 2 ** 30, driverVersion: '32.0.21025.1', logicalCores: 16, os: 'Windows 11 25H2',
}
const profile = {
  cpu: params.get('cpu') ?? 'AMD Ryzen 7 5800X 8-Core Processor', physicalCores: 8, logicalCores: 16,
  ramBytes: Number(params.get('ram') ?? 32) * 2 ** 30, refreshHz: 144, displayWidth: 1920, displayHeight: 1080,
}
let measuring = false
const extra: any[] = [
  { name: 'Saves 2026-12-20 18-41-07', path: 'C:\\Vannum\\save-backups\\Saves 2026-12-20 18-41-07', created: 1798218067, slots: 3, bytes: 41_000_000 },
]
mockWindows('main')
mockIPC((cmd, args: any) => {
  switch (cmd) {
    case 'bootstrap':
      return {
        platform, startupStatus: null, firstRun: false, appVersion: '0.5.11', baseVersion: '0.9.0', systemLanguage: 'en',
        config, configPath: 'C:\\Vannum\\launcher-config.json', defaultLaunch: launch, singleKeyActions: [], definitions: defs, notice: null,
      }
    case 'hardware_info': return hardware
    case 'system_profile': return profile
    case 'load_settings': return { frame_pacing: 'on', anisotropic_filtering: 'on', upscaler: 'fsr', upscaler_mode: 'quality' }
    case 'check_setup': return ''
    case 'pc_checks': return [{ id: 'gpu', title: 'Graphics card', status: 'info', detail: 'AMD Radeon RX 6650 XT · 8 GB VRAM', admin: false, reboot: false }]
    case 'runtime_status': return []
    case 'list_mods': return { mods: [], dir: 'C:\\Vannum\\mods' }
    case 'current_saves': return { slots: 3, bytes: 41_000_000, modified: 1798318067, path: 'C:\\Vannum\\data\\7952987A\\saves' }
    case 'find_saves': return []
    case 'list_save_backups': return []
    case 'load_bindings': return null
    case 'vannum_switches': return switches
    case 'set_vannum_switch': { const s = (switches as any[]).find(x => x.key === args.key); s.value = args.value; s.chosen = true; return switches }
    case 'measure_state': return measuring
    case 'set_measure': measuring = args.on; return measuring
    case 'measure_starts': return 1
    case 'list_extra_backups': return extra
    case 'backup_saves_extra': {
      const b = { name: 'Saves 2026-12-26 12-00-00', path: 'C:\\Vannum\\save-backups\\Saves 2026-12-26 12-00-00', created: Date.now() / 1000, slots: 3, bytes: 41_000_000 }
      extra.unshift(b); return b
    }
    case 'plugin:window|is_maximized': return false
    case 'plugin:event|listen': return 1
    default: return null
  }
})
await import('../src/main.ts')
