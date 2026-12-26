// Larp-Vannum: what this PC is, in the terms the settings advice needs. Everything here is a
// best guess from names and sizes (no benchmark runs), so the words say "likely".

import type { Hardware } from '../types'

export interface SystemProfile {
  cpu: string
  physicalCores: number
  logicalCores: number
  ramBytes: number
}

/** 1 (entry) to 4 (top). */
export type Tier = 1 | 2 | 3 | 4

export interface PcRead {
  gpu: string
  gpuTier: Tier
  vendor: 'nvidia' | 'amd' | 'intel' | 'other'
  /** RTX 40 or newer (DLSS frame generation, newer DLSS models). */
  rtx40: boolean
  /** RTX 50 or RDNA 4 (neural rendering). */
  newest: boolean
  vramGb: number
  cpu: string
  cpuTier: Tier
  cores: number
  threads: number
  ramGb: number
  /** Output pixels and the share the upscaler renders. */
  width: number
  height: number
  renderScale: number
  /** How hard each part is pushed in this game, about 0.5 (relaxed) to 1.5 (the limit). */
  gpuLoad: number
  cpuLoad: number
  vramLoad: number
  /** What most likely sets the frame rate in the city. */
  limit: 'processor' | 'graphics card' | 'video memory'
  verdict: string
}

const clampTier = (score: number): Tier => Math.max(1, Math.min(4, Math.round(score))) as Tier

export function gpuTier(name: string, vramGb: number): Tier {
  const n = name.toLowerCase()
  const plus = /\bti\b|super|\bxtx\b/.test(n) ? 0.35 : /\bxt\b/.test(n) ? 0.3 : 0
  const rtx = n.match(/rtx\s*(?:pro\s*)?(\d)0(\d)0/)
  if (rtx) {
    const gen = Number(rtx[1]), cls = Number(rtx[2])
    const base = cls <= 5 ? 1 : cls === 6 ? 2 : cls === 7 ? 3 : 4
    return clampTier(base + plus + ({ 2: -0.8, 3: 0, 4: 0.5, 5: 0.9 } as Record<number, number>)[gen] - (cls === 9 ? 0 : 0.1))
  }
  const rx = n.match(/rx\s*(\d)(\d)\d0/)
  if (rx) {
    const gen = Number(rx[1]), cls = Number(rx[2])
    const base = cls <= 5 ? 1 : cls === 6 ? 2 : cls === 7 ? 3 : 4
    return clampTier(base + plus + ({ 5: -1, 6: 0, 7: 0.5, 9: 0.9 } as Record<number, number>)[gen] - 0.1)
  }
  if (/arc\s*[ab]7|b580/.test(n)) return 2
  if (/arc|iris|uhd|radeon\(tm\) graphics|vega/.test(n)) return 1
  return clampTier(vramGb >= 16 ? 3 : vramGb >= 10 ? 2.5 : 2)
}

export function cpuTier(name: string, cores: number, threads: number): Tier {
  const n = name.toLowerCase()
  const ryzen = n.match(/ryzen\s*(?:ai\s*)?\d\s*(?:pro\s*)?(\d)(\d)\d\d(x3d)?/)
  if (ryzen) {
    const gen = Number(ryzen[1])
    const zen = ({ 1: 1, 2: 1.2, 3: 1.6, 4: 1.6, 5: 2.5, 6: 2.6, 7: 3.2, 8: 3.0, 9: 3.6 } as Record<number, number>)[gen] ?? 2
    return clampTier(zen + (ryzen[3] ? 0.6 : 0) + (cores >= 8 ? 0.2 : cores <= 6 ? -0.3 : 0))
  }
  const ultra = n.match(/core\(tm\)\s*ultra\s*(\d)|core\s*ultra\s*(\d)/)
  if (ultra) return clampTier(3 + (Number(ultra[1] ?? ultra[2]) >= 7 ? 0.2 : -0.2))
  const core = n.match(/i([3579])-(\d{4,5})/)
  if (core) {
    const model = core[2]
    const gen = model.length === 5 ? Number(model.slice(0, 2)) : Number(model[0])
    const base = gen >= 13 ? 3.1 : gen === 12 ? 2.8 : gen === 11 ? 2.0 : gen === 10 ? 1.8 : 1.3
    return clampTier(base + (core[1] === '9' ? 0.2 : core[1] === '3' ? -0.6 : core[1] === '5' ? -0.2 : 0))
  }
  return clampTier(threads >= 16 ? 2.5 : threads >= 12 ? 2 : 1.4)
}

/** The share of output pixels each upscaler mode renders. */
export function renderScaleOf(upscaler: string, mode: string): number {
  if (upscaler === 'off') return 1
  const side = ({
    native: 1, 'ultra quality': 0.77, quality: 0.667, balanced: 0.58, performance: 0.5, 'ultra performance': 0.333,
  } as Record<string, number>)[mode] ?? 0.667
  return side * side
}

export function readPc(
  hw: Hardware | undefined,
  sys: SystemProfile | undefined,
  out: { width: number; height: number; upscaler: string; mode: string },
): PcRead {
  const gpu = hw?.gpu?.replace(/^(AMD|NVIDIA|Intel\(R\))\s+/i, '').trim() || 'Unknown graphics card'
  const vramGb = hw?.vramBytes ? Math.round(hw.vramBytes / 2 ** 30) : 8
  const vendor = hw?.vendorId === 0x10de ? 'nvidia' : hw?.vendorId === 0x1002 ? 'amd' : hw?.vendorId === 0x8086 ? 'intel' : 'other'
  const tierG = gpuTier(hw?.gpu ?? '', vramGb)
  const threads = sys?.logicalCores || hw?.logicalCores || 8
  const cores = sys?.physicalCores || Math.max(1, Math.round(threads / 2))
  const cpu = (sys?.cpu || '').replace(/\s+\d+-Core Processor$/i, '').replace(/\(R\)|\(TM\)/gi, '').replace(/\s+/g, ' ').trim() || 'Unknown processor'
  const tierC = cpuTier(sys?.cpu ?? '', cores, threads)
  const ramGb = sys?.ramBytes ? Math.round(sys.ramBytes / 2 ** 30) : 16
  const renderScale = renderScaleOf(out.upscaler, out.mode)
  const megapixels = (out.width * out.height * renderScale) / 1e6
  // Megapixels a card of each tier draws at about 50 fps in this game.
  const capacity = { 1: 0.9, 2: 1.6, 3: 2.6, 4: 4.2 }[tierG]
  const gpuLoad = Math.max(0.4, Math.min(1.6, megapixels / capacity))
  // The translation layer makes this game heavy on the processor in busy streets.
  const cpuLoad = Math.max(0.5, Math.min(1.5, 1.45 - (tierC - 1) * 0.22))
  const vramLoad = vramGb <= 6 ? 1.6 : vramGb <= 8 ? 1.45 : vramGb <= 10 ? 1.2 : vramGb <= 12 ? 1 : 0.6
  const limit = vramGb <= 6 ? 'video memory' : gpuLoad > cpuLoad ? 'graphics card' : 'processor'
  const res = `${out.width}×${out.height}`
  const verdict = limit === 'processor'
    ? `In busy streets your processor most likely sets the pace. At ${res}${renderScale < 1 ? ' with upscaling' : ''} your ${gpu} has room left, so settings that ease the processor matter most${vramGb <= 8 ? ', and video memory is the next limit' : ''}.`
    : limit === 'graphics card'
      ? `At ${res} your ${gpu} is most likely the limit. Upscaling and the heavier lighting settings change the frame rate most${vramGb <= 8 ? '. With 8 GB, watch video memory too' : ''}.`
      : `With ${vramGb} GB of video memory, running out of it is the likely limit. Texture memory and resolution matter most.`
  return {
    gpu, gpuTier: tierG, vendor, vramGb, cpu, cpuTier: tierC, cores, threads, ramGb,
    rtx40: vendor === 'nvidia' && /rtx\s*(?:pro\s*)?[45]0\d0/i.test(hw?.gpu ?? ''),
    newest: /rtx\s*(?:pro\s*)?50\d0|rx\s*9\d{3}|blackwell/i.test(hw?.gpu ?? '') || hw?.arch === 'rdna4' || hw?.arch === 'blackwell',
    width: out.width, height: out.height, renderScale, gpuLoad, cpuLoad, vramLoad, limit, verdict,
  }
}
