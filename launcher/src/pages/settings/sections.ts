import {
  advancedEngineFields, advancedOverrideFields, dualsenseFields, gameTabLaunchFields,
  gameTabPathKeys, graphicsTabFields, keybindGroups, memoryFields, postfxFields, settingsTabs, stickFields, upscalingTabFields, worldFields,
} from '../../controls'
import type { Definition, SettingsTab } from '../../types'
import { bindingDefaults } from './bindings'

export type Section = { id: SettingsTab; label: string; keys: string[] }

export function settingsSections(definitions: Iterable<Definition>, overrides: readonly string[] = []): Section[] {
  // Vannum lab is drawn by src/vannum/tune.ts from F10 > Vannum's switches in the game's file.
  const sections: Record<Exclude<SettingsTab, 'vannum'>, string[]> = {
    graphics: graphicsTabFields,
    upscaling: upscalingTabFields,
    memory: memoryFields,
    quality: worldFields,
    effects: postfxFields,
    keybinds: [...Object.keys(bindingDefaults), ...keybindGroups.flatMap(group => group.actions.map(action => action.key))],
    controller: [...dualsenseFields, ...stickFields],
    game: ['language', 'uiScale', 'theme', 'palette', 'version', 'rememberWindowState', 'desktopShortcut', ...overrides.map(id => 'runner-' + id), ...gameTabLaunchFields],
    folders: [...gameTabPathKeys, 'importSaves', 'driverProfile'],
    advanced: [...advancedEngineFields, ...advancedOverrideFields, 'shaderReplace'],
    experimental: [...definitions].filter(def => def.advanced).map(def => def.key),
  }
  return settingsTabs.filter(tab => tab.id !== 'vannum')
    .map(tab => ({ ...tab, keys: sections[tab.id as keyof typeof sections] }))
}

// Only When::Start settings must wait for another launch. When::Reset
// settings can also take effect when the game recreates its renderer.
export const startOnly = new Set([
  'resolution', 'hdr', 'depth_of_field', 'vignette', 'aim_vignette', 'dark_edges',
  'heat_haze', 'reflection_quality', 'rt_local_shadows', 'prompts', 'texture_sharpness',
  'anisotropic_filtering', 'full_reflections',
])
