// Larp-Vannum: the Settings page arranged by what the player wants to fix.
//
// The rows themselves still come from the shared renderers (so every control keeps its
// handlers); this file reshapes them: explanations move into a hover card beside the name,
// each rated row says what it changes on this PC, rows are ordered by that, the ones that
// barely matter fold away, and a video memory bar sits on top and previews a choice while
// the pointer rests on it. Words are English only for now.

import { evaluateConfigFit, type ConfigFit } from '../budget'
import { tx } from '../render'
import { state } from '../state'
import type { SettingsTab } from '../types'
import { escapeHtml as esc, personal } from './impact'
import { renderScaleOf, type PcRead } from './pc'
import { vannumRow } from './tune'
import './goals.css'

/** The pages drawn as goals: ordered by effect, with the video memory bar on top. */
export const GOAL_TABS = new Set<SettingsTab>(['upscaling', 'memory', 'quality', 'effects', 'graphics'])

/** The short line under each page name in the list. */
export const GOAL_SUB: Partial<Record<SettingsTab, string>> = {
  upscaling: 'Frame rate, even frames',
  memory: 'Late textures, stutter',
  quality: 'Detail, sharpness, distance',
  effects: 'Blur, vignette, filters',
  graphics: 'Resolution, HDR, overlay',
  vannum: 'Engine switches (F10)',
  keybinds: 'Keys and mouse',
  controller: 'Sticks and DualSense',
  game: 'Language, look, updates',
  folders: 'Game, saves, cache',
  advanced: 'Fine-tuning and overrides',
  experimental: 'Untested engine settings',
}

const svg = (d: string) => `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`
export const GOAL_ICON: Partial<Record<SettingsTab, string>> = {
  upscaling: svg('<path d="M1 11c2.5 0 2.5-6 5-6s2.5 6 5 6 2.5-4 4-4"/>'),
  memory: svg('<rect x="1.5" y="4" width="13" height="8" rx="1.5"/><path d="M4 4V2.5M8 4V2.5M12 4V2.5M4 13.5V12M8 13.5V12M12 13.5V12"/>'),
  quality: svg('<path d="M8 2.5 9.6 6l3.9.4-2.9 2.6.9 3.8L8 10.8 4.5 12.8l.9-3.8L2.5 6.4 6.4 6z"/>'),
  effects: svg('<circle cx="8" cy="8" r="5.5"/><circle cx="8" cy="8" r="2"/>'),
  graphics: svg('<rect x="1.5" y="2.5" width="13" height="9" rx="1.5"/><path d="M5.5 14h5"/>'),
  vannum: svg('<path d="M8 1.5 14 5v6l-6 3.5L2 11V5z"/>'),
  keybinds: svg('<rect x="1.5" y="4" width="13" height="8" rx="1.5"/><path d="M4 7h.01M6.5 7h.01M9 7h.01M11.5 7h.01M5 9.5h6"/>'),
  controller: svg('<rect x="1.5" y="4.5" width="13" height="7" rx="3.5"/><path d="M5 6.5v3M3.5 8h3M11 7.5h.01M12.5 9h.01"/>'),
  game: svg('<path d="M2 4.5h12M2 8h12M2 11.5h7"/>'),
  folders: svg('<path d="M1.5 4.5a1 1 0 0 1 1-1h3l1.5 1.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-10.5a1 1 0 0 1-1-1z"/>'),
  advanced: svg('<path d="M3 4h10M3 8h10M3 12h10"/><circle cx="6" cy="4" r="1.2"/><circle cx="10" cy="8" r="1.2"/><circle cx="5" cy="12" r="1.2"/>'),
  experimental: svg('<path d="M6 1.5h4M7 1.5v4L3 13a1 1 0 0 0 .9 1.5h8.2A1 1 0 0 0 13 13L9 5.5v-4"/>'),
}

function intro(id: SettingsTab, read: PcRead): string {
  switch (id) {
    case 'upscaling':
      return read.limit === 'processor' ? 'On your PC the processor sets the pace in busy streets.'
        : read.limit === 'graphics card' ? 'On your PC the graphics card sets the pace.'
          : 'On your PC video memory is the tightest part.'
    case 'memory': return `Too little left on your ${read.vramGb} GB card means late textures and stutter.`
    case 'quality': return 'How sharp and detailed the world looks.'
    case 'effects': return 'Camera effects: mostly taste, not speed.'
    case 'graphics': return 'Your screen, HDR and the F9 overlay.'
    default: return ''
  }
}

// From vram-model.json (the engine's estimate): MB that one or two texture levels free,
// for cards under and over 10 GB. tests/goals.test.mjs keeps these in step.
const model = { split: 10240, texture_one: [150, 320], texture_two: [250, 560] }

const gb = (n: number) => (Math.round(n * 10) / 10).toFixed(1)

/** Which segment colour each part of the estimate gets. */
function shade(id: string): string {
  return id === 'console' ? 'game' : id === 'resolution' ? 'res' : 'fx'
}

export type MemPreview = { delta: number; label: string }

/** The video memory bar. `fit` comes from VODKA's estimate (src/budget.ts). */
export function memStrip(fit: ConfigFit, preview?: MemPreview): string {
  if (!fit.budget_gb) return ''
  const reserve = Math.max(0, fit.total_vram_gb - fit.budget_gb)
  const used = fit.estimated_gb + reserve
  const scale = Math.max(used + Math.max(0, preview?.delta ?? 0), fit.total_vram_gb)
  const pct = (g: number) => `${Math.max(0, 100 * g / scale).toFixed(2)}%`
  const spare = fit.budget_gb - fit.estimated_gb
  const verdict = fit.verdict === 'over' ? `Over by ${gb(-spare)} GB`
    : fit.verdict === 'tight' ? `Tight, ${gb(Math.max(0, spare))} GB spare` : `Fits, ${gb(spare)} GB spare`
  const parts = [
    `<span class="seg win" style="width:${pct(reserve)}"></span>`,
    ...fit.segments.map(s => `<span class="seg ${shade(s.id)}" style="width:${pct(s.gb)}"></span>`),
  ].join('')
  let ghost = ''
  let note = ''
  if (preview) {
    const size = Math.abs(preview.delta)
    const left = preview.delta < 0 ? used - size : used
    ghost = `<span class="ghost" style="left:${pct(left)};width:${pct(size)}"></span>`
    note = `<span class="mem-preview">${esc(preview.label)} would ${preview.delta < 0 ? 'free' : 'use'} <b>${gb(size)} GB</b>${preview.delta < 0 ? '' : ' more'}</span>`
  }
  const legend = [
    `<span><i class="win"></i>Kept free for Windows ${gb(reserve)}</span>`,
    ...fit.segments.map(s => `<span><i class="${shade(s.id)}"></i>${s.id === 'console' ? `Game world (${tx(s.labelKey)})` : tx(s.labelKey)} ${gb(s.gb)}</span>`),
  ].join('')
  const reasons = fit.reasons.map(r => `<p class="mem-reason">${tx(r.key, ...r.params)}</p>`).join('')
  return `<section class="mem-strip ${fit.verdict}" id="mem-strip" aria-label="Video memory, estimated">
    <div class="mem-head">
      <span class="mem-title">Video memory, estimated</span>
      <span class="mem-num">${gb(used)}<small>of ${gb(fit.total_vram_gb)} GB</small></span>
      <span class="mem-verdict"><i></i>${verdict}</span>
    </div>
    <div class="mem-bar" aria-hidden="true">${parts}${ghost}</div>
    <div class="mem-legend">${legend}${note}</div>
    ${reasons}
  </section>`
}

/** What a choice would do to the estimate, while the pointer or focus rests on it. */
export function previewOf(button: HTMLElement): MemPreview | undefined {
  const { segKind: kind, segKey: key, segValue: value } = button.dataset
  if (!kind || !key || value === undefined) return undefined
  if (!state.settingsLoaded || state.hardwarePending || !state.hardware || button.getAttribute('aria-checked') === 'true') return undefined
  const values = { ...state.values, ...state.pendingSettingWrites }
  const now = evaluateConfigFit(state.hardware, state.config, values)
  const config = kind === 'option' ? { ...state.config, launch: { ...state.config.launch, [key]: value } } : state.config
  const then = evaluateConfigFit(state.hardware, config, kind === 'setting' ? { ...values, [key]: value } : values)
  const delta = then.estimated_gb - now.estimated_gb
  if (Math.abs(delta) < 0.05) return undefined
  const label = button.querySelector('.tile-name')?.textContent ?? button.textContent ?? ''
  return { delta, label: label.trim() }
}

const LEVEL_WORD = { big: 'Big', some: 'Noticeable' } as const
const bars = (n: number) => `<svg viewBox="0 0 14 14" aria-hidden="true"><path fill="currentColor" d="${['M3 12V8h2v4z', 'M3 12V8h2v4zm3 0V5h2v7z', 'M3 12V8h2v4zm3 0V5h2v7zm3 0V2h2v10z'][n - 1]}"/></svg>`

/** Hover cards for explanations, the effect line and a plain "Reset" on changed rows. */
export function shapeRows(block: HTMLElement, read: PcRead | undefined): void {
  for (const row of block.querySelectorAll<HTMLElement>('.setting-row[data-row-key]')) {
    if (row.dataset.shaped) continue
    row.dataset.shaped = '1'
    const key = row.dataset.rowKey!
    const info = row.querySelector<HTMLElement>('.setting-info')
    const label = row.querySelector<HTMLElement>('.setting-label')
    if (!info || !label) continue
    const p = read ? personal(key, read) : undefined
    row.dataset.level = p?.level ?? 'unrated'
    row.dataset.score = String(p?.score ?? 0)
    // A dimmed row's text says why it is off: keep that in view.
    const keep = row.classList.contains('is-dimmed')
    const texts: string[] = []
    for (const desc of info.querySelectorAll<HTMLElement>('.setting-desc, .imp-why')) {
      if (keep && desc === info.querySelector('.setting-desc')) continue
      if (desc.innerHTML.trim()) texts.push(desc.innerHTML.trim())
      desc.remove()
    }
    if (p && p.level !== 'na' && p.level !== 'none') texts.push(`<em>${esc(p.reason)}</em>`)
    if (texts.length) {
      const name = label.textContent?.trim() ?? ''
      label.insertAdjacentHTML('afterend', `<span class="tip" tabindex="0" aria-label="What ${esc(name)} does">
        <span class="tip-i" aria-hidden="true">i</span><span class="tip-card" role="tooltip">${texts.map(text => `<span>${text}</span>`).join('')}</span></span>`)
    }
    const head = row.querySelector('.setting-label-row') ?? label
    if (p && (p.level === 'big' || p.level === 'some')) {
      head.insertAdjacentHTML('afterend', `<span class="effect ${p.level}">${bars(p.level === 'big' ? 3 : 2)}${LEVEL_WORD[p.level]} on your PC: ${p.axis ?? 'speed'}</span>`)
    } else if (p?.level === 'na') {
      head.insertAdjacentHTML('afterend', `<span class="effect na">${esc(p.reason)}</span>`)
    }
    if (row.classList.contains('is-modified')) {
      const revert = row.querySelector<HTMLButtonElement>('.revert-btn')
      if (revert) {
        const attrs = [...revert.attributes].filter(a => a.name.startsWith('data-')).map(a => `${a.name}="${esc(a.value)}"`).join(' ')
        info.insertAdjacentHTML('beforeend', `<div class="changed-line">Changed<button type="button" class="link-btn" ${attrs}${revert.disabled ? ' disabled' : ''}>Reset to default</button></div>`)
      }
    }
  }
}

function tiers(read: PcRead): number {
  return read.vramGb * 1024 >= model.split ? 1 : 0
}

/** Bigger, labelled choices for the few settings where seeing the cost helps. */
function shapeControls(block: HTMLElement, read: PcRead): void {
  const consoleRow = block.querySelector<HTMLElement>('.setting-row[data-row-key="console"]')
  if (consoleRow && state.hardware) {
    const values = { ...state.values, ...state.pendingSettingWrites }
    for (const btn of consoleRow.querySelectorAll<HTMLButtonElement>('.seg-btn[data-seg-value]')) {
      const fit = evaluateConfigFit(state.hardware, { ...state.config, launch: { ...state.config.launch, console: btn.dataset.segValue! } }, values)
      const base = fit.segments.find(s => s.id === 'console')
      btn.innerHTML = `<span class="tile-name">${btn.innerHTML}</span>${base ? `<span class="tile-sub">Game: <b>${gb(base.gb)} GB</b></span>` : ''}`
    }
    consoleRow.querySelector('.segmented')?.classList.add('tiles')
  }
  const textures = block.querySelector<HTMLElement>('.setting-row[data-row-key="texture_detail"]')
  if (textures) {
    const tier = tiers(read)
    const sub: Record<string, string> = {
      default: 'Sharpest',
      '1 level down': `Frees about <b>${model.texture_one[tier]} MB</b>`,
      '2 levels down': `Frees about <b>${model.texture_two[tier]} MB</b>`,
    }
    for (const btn of textures.querySelectorAll<HTMLButtonElement>('.seg-btn[data-seg-value]')) {
      const text = sub[btn.dataset.segValue!]
      btn.innerHTML = `<span class="tile-name">${btn.innerHTML}</span>${text ? `<span class="tile-sub">${text}</span>` : ''}`
    }
    textures.querySelector('.segmented')?.classList.add('tiles')
  }
  const mode = block.querySelector<HTMLElement>('.setting-row[data-row-key="upscaler_mode"]')
  const select = mode?.querySelector<HTMLSelectElement>('select')
  if (mode && select) {
    const order = ['native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance']
    const SHORT: Record<string, string> = {
      default: 'Auto', auto: 'Auto', native: 'Native', 'ultra quality': 'Ultra', quality: 'Quality',
      balanced: 'Balanced', performance: 'Perf.', 'ultra performance': 'Ultra perf.',
    }
    const opts = [...select.options].map(o => ({ value: o.value, text: o.text, off: o.disabled, on: o.selected }))
    const auto = opts.find(o => o.value === 'default' || o.value === 'auto')
    const steps = opts.filter(o => o !== auto).sort((a, b) => order.indexOf(a.value) - order.indexOf(b.value))
    const current = opts.find(o => o.on)?.value ?? 'default'
    const button = (o: typeof opts[number], cls: string) => `<button type="button" class="seg-btn ${cls}" role="radio"
      data-seg-kind="setting" data-seg-key="upscaler_mode" data-seg-value="${esc(o.value)}" aria-checked="${o.on}"
      tabindex="${o.on ? 0 : -1}"${o.off || select.disabled ? ' disabled' : ''} title="${esc(o.text)}">${esc(SHORT[o.value] ?? o.text.replace(/\s*[·(].*$/, ''))}</button>`
    const effective = current === 'default' || current === 'auto'
      ? (state.config.launch.console === 'series-x' ? 'performance' : 'quality') : current
    const up = state.values.upscaler ?? 'default'
    const side = Math.sqrt(renderScaleOf(up === 'default' ? 'fsr' : up, effective))
    const readout = up === 'off' ? 'Upscaling is off' : `Draws <b>${Math.floor(read.width * side)}×${Math.floor(read.height * side)}</b> and scales to ${read.width}×${read.height}`
    const at = Math.max(0, steps.findIndex(o => o.value === effective))
    const fill = steps.length > 1 ? (100 * at) / (steps.length - 1) : 0
    const cell = mode.querySelector<HTMLElement>('.setting-control-cell')!
    cell.classList.add('scale-cell')
    select.closest('.select-wrap')?.remove()
    cell.insertAdjacentHTML('beforeend', `<div class="scale" style="--fill:${fill.toFixed(1)}%">
      <div class="scale-ends"><span>Sharper</span><span>Faster</span></div>
      <div class="segmented scale-steps" role="radiogroup" aria-label="Upscaler quality">
        ${auto ? button(auto, 'scale-auto') : ''}${steps.map(o => button(o, '')).join('')}
      </div>
      <p class="scale-readout">${readout}</p>
    </div>`)
  }
  const budget = block.querySelector<HTMLElement>('.setting-row[data-row-key="vannum:stream_budget"]')
  if (budget) {
    budget.querySelector('.segmented')?.classList.add('budget-steps')
    budget.querySelector('.setting-control-cell')?.classList.add('stack-cell')
    if (read.vramGb <= 8) {
      for (const btn of budget.querySelectorAll<HTMLButtonElement>('[data-vannum-value]')) {
        const mb = Number(btn.dataset.vannumValue)
        if (mb === 2459) btn.insertAdjacentHTML('beforeend', '<span class="best">Best for 8 GB</span>')
        if (mb >= 2800) btn.classList.add('risky')
      }
      budget.querySelector('.setting-control-cell')?.insertAdjacentHTML('beforeend',
        '<p class="scale-readout">Above 2.4 GB an 8 GB card runs out in the city.</p>')
    }
  }
}

function group(title: string, count: number, rows: HTMLElement[]): HTMLElement {
  const wrap = document.createElement('div')
  wrap.className = 'goal-group'
  wrap.innerHTML = title ? `<h3 class="goal-group-title">${title}<small>${count} setting${count === 1 ? '' : 's'}</small></h3>` : ''
  const list = document.createElement('div')
  list.className = 'flat-rows'
  list.append(...rows)
  wrap.append(list)
  return wrap
}

/** Turn one rendered section into a goal page. */
export function shapeGoal(block: HTMLElement, id: SettingsTab, label: string, read: PcRead): void {
  block.classList.add('goal-page')
  if (id === 'memory' && state.vannumSwitches?.some(s => s.key === 'stream_budget')) {
    const first = block.querySelector('.flat-rows')
    first?.insertAdjacentHTML('afterbegin', vannumRow('stream_budget'))
    const added = first?.querySelector<HTMLElement>('.setting-row[data-row-key="vannum:stream_budget"]')
    if (added) {
      const name = added.querySelector('.setting-label')
      if (name) name.textContent = 'Texture memory'
    }
  }
  shapeRows(block, read)
  shapeControls(block, read)
  const rows = [...block.querySelectorAll<HTMLElement>('.setting-row[data-row-key]')]
  const most = rows.filter(r => r.dataset.level === 'big' || r.dataset.level === 'some')
    .sort((a, b) => Number(b.dataset.score) - Number(a.dataset.score))
  // Rows that can't be used on this PC right now fold away with the ones that barely matter.
  const unusable = (r: HTMLElement) => r.classList.contains('is-dimmed') && r.dataset.level === 'unrated'
  const other = rows.filter(r => r.dataset.level === 'unrated' && !unusable(r))
  const little = rows.filter(r => ['small', 'none', 'na'].includes(r.dataset.level!) || unusable(r))
  // Remove the now-empty row lists, keep anything else (presets, notes) on top.
  for (const list of block.querySelectorAll('.flat-rows, .adv-section')) list.remove()
  block.insertAdjacentHTML('afterbegin', `<div class="goal-intro"><h2>${tx(label)}</h2><p>${esc(intro(id, read))}</p></div>`)
  if (most.length) block.append(group('Most effect on your PC', most.length, most))
  if (other.length) block.append(group(most.length ? 'Other settings' : '', other.length, other))
  if (little.length) {
    const fold = document.createElement('details')
    fold.className = 'goal-more'
    fold.open = little.some(r => r.classList.contains('is-modified')) && !most.length && !other.length
    fold.innerHTML = `<summary><b>${little.length} more setting${little.length === 1 ? '' : 's'}</b> that barely change speed on your PC</summary>`
    const list = document.createElement('div')
    list.className = 'flat-rows'
    list.append(...little.sort((a, b) => Number(b.dataset.score) - Number(a.dataset.score)))
    fold.append(list)
    block.append(fold)
  }
}

let previewWired = false
/** Show what a choice would do on the bar while the pointer or focus rests on it. */
export function wireMemPreview(fit: () => ConfigFit): void {
  if (previewWired) return
  previewWired = true
  let shown: HTMLElement | null = null
  const draw = (target: HTMLElement | null) => {
    if (target === shown) return
    shown = target
    const strip = document.getElementById('mem-strip')
    if (!strip) return
    strip.outerHTML = memStrip(fit(), target ? previewOf(target) : undefined)
  }
  const pick = (event: Event) => (event.target as Element | null)?.closest?.<HTMLElement>('.goal-page [data-seg-key]') ?? null
  document.addEventListener('mouseover', event => draw(pick(event)))
  document.addEventListener('focusin', event => draw(pick(event)))
}
