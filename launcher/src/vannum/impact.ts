// Larp-Vannum: how much each setting is likely to change, and what that means on this PC.
//
// Each entry rates four things from 0 (nothing) to 3 (a lot): the graphics card's work
// (`gpu`), the processor's (`cpu`), video memory (`vram`) and how much the picture changes
// (`look`), plus `smooth` for settings that change stutter rather than the average. The
// ratings come from VODKA's notes, our own measurements on an RX 6650 XT and the game's
// known costs; the personal part weighs them by what limits this PC (`pc.ts`). Words are
// English only for now.

import type { PcRead } from './pc'

type Only = 'nvidia' | 'rtx40' | 'newest' | 'fg'
export interface Impact {
  gpu: number
  cpu: number
  vram: number
  look: number
  smooth?: number
  only?: Only
  /** One sentence: what it does to the game, in plain words. */
  why: string
}

const e = (gpu: number, cpu: number, vram: number, look: number, why: string, more: Partial<Impact> = {}): Impact =>
  ({ gpu, cpu, vram, look, why, ...more })

export const IMPACT: Record<string, Impact> = {
  // Speed
  upscaler: e(3, 0, 1, 1, 'Renders fewer pixels and scales the picture up: the biggest lever on the graphics card.'),
  upscaler_mode: e(3, 0, 1, 2, 'How many pixels are rendered before scaling: Quality is sharper, Performance is faster.'),
  upscaler_sharpening: e(0, 0, 0, 1, 'Crisper edges after upscaling. Costs almost nothing.'),
  upscaler_sharpener: e(0, 0, 0, 1, 'Which sharpening filter is used. A matter of taste.'),
  frame_generation: e(0, 0, 1, 1, 'Adds made-up frames between real ones: smoother motion, but more delay and ghosting on fast cars.', { smooth: 2, only: 'fg' }),
  frame_generator: e(0, 0, 1, 1, 'Which frame generator is used, when frame generation is on.', { only: 'fg' }),
  useMfgUnlocker: e(0, 0, 0, 0, 'Lets older RTX cards use DLSS frame generation.', { only: 'nvidia' }),
  frame_rate: e(1, 1, 0, 0, 'A cap keeps frames even and the PC cooler. A cap you can hold beats a higher one you miss.', { smooth: 2 }),
  frame_pacing: e(0, 0, 0, 0, 'Spaces frames evenly when the processor cannot keep up: smoother, not more fps.', { smooth: 3 }),
  reflex: e(0, 0, 0, 0, 'Cuts input delay on NVIDIA cards.', { smooth: 1, only: 'nvidia' }),
  frame_warp: e(0, 0, 1, 0, 'Shifts the last frame to your newest mouse movement. NVIDIA only.', { smooth: 1, only: 'nvidia' }),
  frame_warp_reach: e(0, 0, 0, 0, 'How far Frame Warp may shift the picture.', { only: 'nvidia' }),
  ray_reconstruction: e(1, 0, 1, 2, 'NVIDIA\'s denoiser for ray-traced light: cleaner reflections, a little slower.', { only: 'nvidia' }),
  neural_rendering: e(3, 0, 2, 3, 'DLSS 5 repaints every frame with an AI model. Very heavy.', { only: 'nvidia' }),
  neural_rendering_scale: e(2, 0, 1, 1, 'The resolution DLSS 5 works at.', { only: 'newest' }),
  vsync: e(0, 0, 0, 0, 'Stops tearing, can add delay. With a capped frame rate it rarely matters.', { smooth: 1 }),
  allowTearing: e(0, 0, 0, 0, 'Lets frames show the moment they are ready. Lower delay, possible tearing.', { smooth: 1 }),
  sync_interval: e(0, 0, 0, 0, 'Waits for 1, 2 or more screen refreshes per frame.', { smooth: 1 }),
  // Screen
  console: e(2, 1, 3, 2, 'Series S uses the console\'s lower-memory setup: far less video memory, a little less detail.'),
  resolution: e(3, 0, 2, 3, 'Every pixel costs the graphics card. Upscaling is usually the better way to save.'),
  hdr: e(0, 0, 0, 2, 'Brighter highlights on an HDR screen. No speed cost.'),
  display_mode: e(0, 0, 0, 0, 'Borderless or windowed. No speed difference on Windows 11.'),
  perfOverlay: e(0, 0, 0, 0, 'The F9 panel with fps and memory.'),
  // Detail
  texture_detail: e(0, 0, 3, 2, 'Textures one or two levels softer: the surest way to save video memory.'),
  texture_sharpness: e(0, 0, 0, 1, 'How sharp textures stay with upscaling. Soft calms shimmering patterns.'),
  anisotropic_filtering: e(1, 0, 0, 2, 'Roads and walls stay sharp at low angles. Small cost.'),
  full_reflections: e(2, 0, 1, 2, 'Water and glass reflections at full detail instead of half. Costs some fps.'),
  draw_scale: e(1, 3, 1, 2, 'How far objects and grass are drawn. Lower takes work off the processor in the city.'),
  crowd_density: e(0, 3, 1, 1, 'How many people walk the streets. Each one costs the processor.'),
  traffic_density: e(0, 3, 1, 1, 'How many cars drive around. Each one costs the processor.'),
  scaling_mode: e(2, 0, 1, 2, 'The game\'s own render scale, under the upscaler.'),
  taa: e(0, 0, 0, 1, 'The game\'s own anti-aliasing. Only matters without an upscaler.'),
  // Effects
  motion_blur: e(0, 0, 0, 1, 'Blur on fast motion. Taste, almost free.'),
  depth_of_field: e(1, 0, 0, 1, 'Blur outside the focus in cutscenes and aiming.'),
  heat_haze: e(1, 0, 0, 1, 'Shimmer above hot roads.'),
  vignette: e(0, 0, 0, 1, 'Darker screen corners. Taste.'),
  // Advanced
  streamBudget: e(0, 0, 3, 2, 'Video memory for streamed textures: too little and streets load late, too much and it stutters.'),
  cardBudget: e(0, 0, 3, 1, 'The video memory the game may fill before it starts clearing out.'),
  keptMipsMb: e(0, 0, 2, 1, 'Keeps recently used textures on the card to avoid reloading them.'),
  dstorageCacheGb: e(0, 0, 0, 0, 'Disk space for unpacked game data: fewer hitches when you return to a place.', { smooth: 2 }),
  subrenderWorkers: e(0, 3, 0, 0, 'Processor threads that prepare each frame. More helps busy streets on 8+ core CPUs.'),
  asyncCompute: e(1, 0, 0, 0, 'Runs some work side by side on the card. Usually a small gain.'),
  prepareMode: e(0, 1, 0, 0, 'How many shaders are built before play: more waiting now, fewer hitches later.', { smooth: 2 }),
  lazyPipelines: e(0, 1, 0, 0, 'Builds some shaders only when they are first needed.', { smooth: 2 }),
  mipBias: e(0, 0, 1, 1, 'Makes textures sharper or softer at a distance.'),
  dlssPreset: e(1, 0, 0, 1, 'Which DLSS model is used.', { only: 'nvidia' }),
  dlssInt8: e(1, 0, 0, 0, 'Faster Ray Reconstruction on RTX 20 and 30.', { only: 'nvidia' }),
  // Experimental (the game's own engine settings)
  global_illumination_quality: e(3, 0, 1, 2, 'Bounced light from the sky and lamps: one of the heaviest settings.'),
  lighting_quality: e(2, 0, 1, 2, 'Quality of lamps, neon and headlights.'),
  directional_shadow_quality: e(2, 1, 1, 2, 'Sun shadows: their resolution and reach.'),
  local_shadow_quality: e(2, 0, 1, 1, 'Shadows from lamps and headlights.'),
  reflection_quality: e(2, 0, 1, 2, 'Reflections on water, glass and paint.'),
  volumetrics_quality: e(2, 0, 1, 1, 'Fog and light shafts.'),
  water_quality: e(1, 0, 0, 1, 'Waves and water surfaces.'),
  particle_quality: e(1, 1, 0, 1, 'Smoke, sparks and dust.'),
  texture_quality: e(0, 0, 3, 2, 'Texture resolution. The main video memory setting of the game itself.'),
  texture_streaming_quality: e(0, 1, 2, 1, 'How eagerly sharp textures are loaded.'),
  lod_scale: e(1, 3, 1, 2, 'Object detail with distance. Heavy on the processor in the city.'),
  grass_lod: e(2, 1, 0, 1, 'How far grass is drawn.'),
  tessellation: e(1, 0, 0, 1, 'Extra geometry on ground and roofs.'),
  mirror_quality: e(1, 0, 0, 1, 'Mirror detail.'),
  bvh_quality: e(1, 1, 1, 1, 'Detail of the ray-tracing scene.'),
  rt_directional_shadows: e(2, 0, 1, 2, 'Ray-traced sun shadows.'),
  rt_local_shadows: e(2, 0, 1, 1, 'Ray-traced lamp shadows.'),
  hair_simulation_quality: e(1, 1, 0, 1, 'Hair movement.'),
  subsurface_scatter_quality: e(1, 0, 0, 1, 'Light through skin.'),
  shadow_soft_shadows: e(1, 0, 0, 1, 'Softness of shadow edges.'),
  // Vannum's own (F10 > Vannum)
  'vannum:LARP_LIGHT_PROGRAMS': e(3, 0, 0, 1, 'Bounced light built lighter: 35 instead of 23 fps in streets full of lamps here.'),
  'vannum:LARP_TUNED_PROGRAMS': e(1, 0, 0, 0, 'Runs what the program test (F10 > Vannum in a test run) found fastest on this card.'),
  'vannum:LARP_AUTO_DETAIL': e(1, 2, 0, 1, 'Lowers draw distance when fps drops. Objects can pop.'),
  'vannum:LARP_RT_SPREAD_UPDATES': e(1, 1, 0, 0, 'Moving things in reflections update every second frame.'),
  'vannum:LARP_HEAP_DIRECT': e(1, 1, 0, 0, 'Small updates go straight to the card: 1.6 ms a frame here, with Smart Access Memory.'),
  'vannum:LARP_ALIAS_OVERLAP_LIMIT': e(0, 0, 3, 0, 'Packs the picture\'s working memory tighter: about 800 MB less video memory.'),
  'vannum:LARP_COPY_CAP_MB': e(1, 0, 2, 0, 'Keeps more game data on the card instead of normal RAM.'),
  'vannum:stream_budget': e(0, 0, 3, 2, 'Video memory for textures: late streets with too little, stutter with too much.'),
  'vannum:LARP_STREAM_STEADY': e(0, 0, 2, 1, 'Holds texture memory steady instead of growing while you move.', { smooth: 1 }),
  'vannum:LARP_STREAM_ROOM': e(0, 0, 2, 1, 'Lets texture memory borrow free video memory: fewer late textures, map loads faster.'),
  'vannum:LARP_RESIDENCY_PRIORITY': e(0, 0, 2, 0, 'Tells Windows what must stay in video memory when it is full.', { smooth: 1 }),
  'vannum:LARP_ALIAS_KEEP_HEAP': e(1, 0, 2, 0, 'Stays fast after a setting that freezes for a moment.', { smooth: 1 }),
  'vannum:LARP_PRELOAD_NO_DEPTH': e(0, 0, 2, 0, 'Loads only shaders you used before: less video memory, a new place can hitch once.', { smooth: 1 }),
  'vannum:LARP_D16_BIAS': e(0, 0, 0, 2, 'Stops shadows rippling on roads under headlights.'),
  'vannum:LARP_THIN_STREAM_YIELD': e(0, 1, 0, 0, 'Smoother when driving fast, a few percent less fps.', { smooth: 2 }),
}

export type Level = 'big' | 'some' | 'small' | 'none' | 'na'

export interface Personal {
  level: Level
  score: number
  /** What it means on this PC. */
  reason: string
  /** What it mostly changes here, for the line under the setting's name. */
  axis?: 'speed' | 'video memory' | 'smoothness'
}

const NA: Record<Only, (pc: PcRead) => string | null> = {
  nvidia: pc => pc.vendor === 'nvidia' ? null : 'Needs an NVIDIA card.',
  rtx40: pc => pc.rtx40 ? null : 'Needs an RTX 40 or 50 card.',
  newest: pc => pc.newest ? null : 'Needs an RTX 50 or Radeon RX 9000 card.',
  fg: () => null,
}

export function personal(key: string, pc: PcRead): Personal | undefined {
  // Neural rendering's fine-tuning rows follow the main switch: hidden away where it can't run.
  const parent = key.startsWith('neural_rendering_') ? IMPACT.neural_rendering : undefined
  if (parent?.only && NA[parent.only](pc)) return { level: 'na', score: -1, reason: NA[parent.only](pc)! }
  const i = IMPACT[key]
  if (!i) return undefined
  const missing = i.only ? NA[i.only](pc) : null
  if (missing) return { level: 'na', score: -1, reason: missing }
  const gpuW = Math.max(0.55, Math.min(1.45, 0.45 + pc.gpuLoad * 0.75))
  const parts: [number, string, Personal['axis']][] = [
    [i.gpu * gpuW, pc.limit === 'graphics card'
      ? `Changes how hard your ${pc.gpu} works, and it is the limit at your resolution.`
      : `Changes how hard your ${pc.gpu} works; it has room left at ${pc.width}×${pc.height}.`, 'speed'],
    [i.cpu * pc.cpuLoad, pc.limit === 'processor'
      ? `Changes the load on your ${pc.cpu}, which sets the pace in busy streets.`
      : `Changes the load on your ${pc.cpu}.`, 'speed'],
    [i.vram * pc.vramLoad, pc.vramGb <= 8
      ? `Changes video memory use, and ${pc.vramGb} GB is tight in this game.`
      : `Changes video memory use; ${pc.vramGb} GB leaves room.`, 'video memory'],
    [(i.smooth ?? 0) * 0.95, 'Changes how smooth it feels more than the fps number.', 'smoothness'],
  ]
  parts.sort((a, b) => b[0] - a[0])
  const [score, reason, axis] = parts[0]
  const level: Level = score >= 2.95 ? 'big' : score >= 1.3 ? 'some' : score >= 0.5 ? 'small' : 'none'
  const looks = i.look >= 2 && level !== 'big' ? ' Mostly changes how it looks.' : ''
  return { level, score, axis, reason: level === 'none' ? (i.look ? 'Changes the look, not the speed.' : 'Little effect either way.') : reason + looks }
}

export const LEVEL_TEXT: Record<Level, string> = {
  big: 'Big for your PC',
  some: 'Noticeable',
  small: 'Small',
  none: 'No speed effect',
  na: 'Not on your card',
}

const meter = (name: string, value: number): string =>
  `<span class="imp-m" data-m="${name}" title="${name}: ${['none', 'small', 'medium', 'large'][Math.round(value)]}">` +
  [1, 2, 3].map(n => `<i${value >= n - 0.25 ? ' class="on"' : ''}></i>`).join('') + `<b>${name}</b></span>`

/** The badge and meters beside a setting's name, or '' for settings without a rating. */
export function impactBadge(key: string, pc: PcRead | undefined): string {
  const i = IMPACT[key]
  if (!i || !pc) return ''
  const p = personal(key, pc)!
  return `<span class="imp" data-level="${p.level}">
    <span class="imp-meters" aria-hidden="true">${meter('fps', Math.max(i.gpu, i.cpu))}${meter('mem', i.vram)}${meter('look', i.look)}</span>
    <span class="imp-chip">${LEVEL_TEXT[p.level]}</span>
  </span>`
}

/** The line under a setting's description: what it does and what that means here. */
export function impactWhy(key: string, pc: PcRead | undefined): string {
  const i = IMPACT[key]
  if (!i || !pc) return ''
  const p = personal(key, pc)!
  return `<p class="imp-why"><span>${escapeHtml(i.why)}</span> <em>${escapeHtml(p.reason)}</em></p>`
}

/** Rated keys of `keys`, most important for this PC first. */
export function ranked(keys: Iterable<string>, pc: PcRead): { key: string; p: Personal }[] {
  return [...keys]
    .map(key => ({ key, p: personal(key, pc) }))
    .filter((x): x is { key: string; p: Personal } => !!x.p && x.p.level !== 'na')
    .sort((a, b) => b.p.score - a.p.score)
}

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!)
}
