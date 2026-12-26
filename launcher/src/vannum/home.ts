// Larp-Vannum's Home cards: this PC, the settings that matter most on it, the backup folder
// and the test run.

import { launchFields } from '../controls'
import { t } from '../i18n'
import { displayChoice, formatBytes, formatChoiceLabel } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { IMPACT, LEVEL_TEXT, ranked, type Personal } from './impact'
import type { PcRead, Tier } from './pc'
import { pc } from './store'

export function labelOf(key: string): string {
  if (key.startsWith('vannum:')) {
    const s = state.vannumSwitches?.find(x => x.key === key.slice(7))
    return s ? s.label.charAt(0).toUpperCase() + s.label.slice(1) : key.slice(7)
  }
  const def = state.definitions.get(key)
  if (def) return t(def.label)
  const field = launchFields.find(f => f.key === key)
  return field ? t(field.label) : key
}

export function valueOf(key: string): string {
  if (key.startsWith('vannum:')) {
    const s = state.vannumSwitches?.find(x => x.key === key.slice(7))
    if (!s) return ''
    return s.value ? s.choices.find(c => c[0] === s.value)?.[1] ?? s.value : 'game decides'
  }
  if (state.definitions.has(key)) {
    const v = displayChoice(key)
    return !v || v === 'default' ? t('Default') : formatChoiceLabel(v)
  }
  const value = (state.config?.launch as unknown as Record<string, unknown>)?.[key]
  const field = launchFields.find(f => f.key === key)
  const choice = field?.choices?.find(([id]) => id === String(value))
  if (choice) return t(choice[1])
  if (typeof value === 'boolean') return value ? t('On') : t('Off')
  return value == null || value === '' ? t('Default') : String(value)
}

/** Keys the Home ranking can point at: those shown somewhere in Settings. */
function candidates(): string[] {
  const keys = new Set<string>()
  for (const key of Object.keys(IMPACT)) {
    if (key.startsWith('vannum:')) {
      if (state.vannumSwitches?.some(s => s.key === key.slice(7)) && key !== 'vannum:LARP_VANNUM') keys.add(key)
    } else if ((state.definitions.has(key) && !state.definitions.get(key)!.advanced) || launchFields.some(f => f.key === key)) {
      keys.add(key)
    }
  }
  return [...keys]
}

const bar = (tier: number, of = 4): string =>
  `<span class="tier" aria-hidden="true">${Array.from({ length: of }, (_, i) => `<i${i < tier ? ' class="on"' : ''}></i>`).join('')}</span>`

const tierWord = (t: Tier): string => ['', 'entry', 'mid-range', 'strong', 'top'][t]

function tiles(read: PcRead): string {
  const tile = (part: string, name: string, facts: string, tier: number, of: number, note: string, limit: boolean): string => `
    <div class="pc-tile${limit ? ' is-limit' : ''}">
      <span class="pc-part">${part}${limit ? '<span class="pc-limit">likely limit</span>' : ''}</span>
      <strong class="pc-name" title="${esc(name)}">${esc(name)}</strong>
      <span class="pc-facts">${esc(facts)}</span>
      ${bar(tier, of)}
      <span class="pc-note">${esc(note)}</span>
    </div>`
  const vramTier = read.vramGb >= 16 ? 4 : read.vramGb >= 12 ? 3 : read.vramGb >= 10 ? 2.5 : read.vramGb >= 8 ? 2 : 1
  const ramTier = read.ramGb >= 32 ? 4 : read.ramGb >= 24 ? 3 : read.ramGb >= 16 ? 2 : 1
  return `<div class="pc-tiles">
    ${tile('Graphics card', read.gpu, `${tierWord(read.gpuTier)} for this game`, read.gpuTier, 4,
      read.gpuLoad < 0.85 ? 'has room at this resolution' : read.gpuLoad < 1.1 ? 'well used' : 'working at its limit', read.limit === 'graphics card')}
    ${tile('Video memory', `${read.vramGb} GB`, read.vramGb <= 8 ? 'tight for this game' : read.vramGb <= 12 ? 'enough with care' : 'plenty',
      Math.round(vramTier), 4, read.vramGb <= 8 ? 'texture memory needs a balance' : 'textures can stay sharp', read.limit === 'video memory')}
    ${tile('Processor', read.cpu, `${read.cores} cores · ${read.threads} threads`, read.cpuTier, 4,
      `${tierWord(read.cpuTier)}; busy streets lean on it`, read.limit === 'processor')}
    ${tile('Memory', `${read.ramGb} GB RAM`, read.ramGb >= 32 ? 'plenty for caches' : read.ramGb >= 16 ? 'enough' : 'low for this game',
      ramTier, 4, read.ramGb >= 32 ? 'larger unpack cache is fine' : 'keep the page file system managed', false)}
  </div>`
}

export function renderPcCard(): string {
  const read = pc()
  if (!read) return `<section class="vcard pc-card"><h2 class="vcard-title">Your PC</h2><p class="vcard-text">${esc(t('Detecting…'))}</p></section>`
  return `<section class="vcard pc-card" aria-labelledby="pc-card-title">
    <div class="vcard-head">
      <h2 class="vcard-title" id="pc-card-title">Your PC</h2>
      <span class="vcard-aside">${read.width}×${read.height}${read.renderScale < 1 ? ', upscaled' : ''}</span>
    </div>
    ${tiles(read)}
    <p class="pc-verdict">${esc(read.verdict)}</p>
  </section>`
}

/** The settings that matter most here, at most two of each kind so one limit does not fill the list. */
export function topWins(read: PcRead, count = 6): { key: string; p: Personal }[] {
  const all = ranked(candidates().filter(k => !HOME_SKIP.has(k)), read).filter(x => x.p.level === 'big' || x.p.level === 'some')
  const kind = (key: string): string => {
    const i = IMPACT[key]
    const r = read
    const dims: [string, number][] = [['gpu', i.gpu * r.gpuLoad], ['cpu', i.cpu * r.cpuLoad], ['vram', i.vram * r.vramLoad], ['smooth', i.smooth ?? 0]]
    return dims.sort((a, b) => b[1] - a[1])[0][0]
  }
  const taken = new Map<string, number>()
  const out: { key: string; p: Personal }[] = []
  for (const x of all) {
    const k = kind(x.key)
    if ((taken.get(k) ?? 0) >= 2) continue
    taken.set(k, (taken.get(k) ?? 0) + 1)
    out.push(x)
    if (out.length === count) break
  }
  return out
}

/** Advanced duplicates of Vannum's own texture switches: kept off Home. */
const HOME_SKIP = new Set(['streamBudget', 'cardBudget', 'keptMipsMb', 'vannum:LARP_COPY_CAP_MB'])

export function renderWinsCard(): string {
  const read = pc()
  if (!read) return ''
  const rows = topWins(read).map(({ key, p }) => `
    <li class="win" data-level="${p.level}">
      <span class="win-level">${LEVEL_TEXT[p.level]}</span>
      <span class="win-name">${esc(labelOf(key))}</span>
      <span class="win-value">${esc(valueOf(key))}</span>
      <span class="win-reason">${esc(IMPACT[key].why)}</span>
      <button type="button" class="btn sm ghost" data-goto-setting="${esc(key)}">Change</button>
    </li>`).join('')
  return `<section class="vcard wins-card" aria-labelledby="wins-title">
    <div class="vcard-head">
      <h2 class="vcard-title" id="wins-title">What matters most on your PC</h2>
      <button type="button" class="link-btn" data-settings-tab="foryou">Full ranked list</button>
    </div>
    <ol class="wins">${rows}</ol>
  </section>`
}

function when(seconds: number): string {
  const d = new Date(seconds * 1000)
  return d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

export function renderBackupCard(): string {
  const last = state.extraBackups?.[0]
  return `<section class="vcard backup-card" aria-labelledby="backup-title">
    <div class="vcard-head"><h2 class="vcard-title" id="backup-title">Save backups</h2>
      <button type="button" class="link-btn" data-tab="Saves">All backups</button></div>
    <p class="vcard-text">${last
      ? `Last copy: <strong>${esc(when(last.created))}</strong>, ${last.slots} saves, ${esc(formatBytes(last.bytes))}.`
      : state.extraBackups ? 'No copy in your backup folder yet.' : 'Checking your backup folder…'}</p>
    <div class="vcard-actions">
      <button type="button" class="btn primary" data-vannum="backup-now"${state.extraBusy ? ' disabled' : ''}>${state.extraBusy ? 'Backing up…' : 'Back up saves now'}</button>
      <button type="button" class="btn ghost" data-vannum="open-backups">Open folder</button>
    </div>
  </section>`
}

export function renderTestCard(): string {
  const on = state.measuring === true
  return `<section class="vcard test-card${on ? ' is-on' : ''}" aria-labelledby="test-title">
    <div class="vcard-head"><h2 class="vcard-title" id="test-title">Test run</h2>
      <button type="button" class="link-btn" data-tab="Logs">How to test</button></div>
    <p class="vcard-text">${on
      ? 'On: the next game start measures everything and writes a detailed log. Turn it off for normal play.'
      : 'Off. Turn it on before a session you want to measure; it costs a few percent fps.'}</p>
    <div class="vcard-actions">
      <button type="button" class="switch-btn" role="switch" aria-checked="${on}" data-vannum="measure-toggle"${state.measuring === undefined ? ' disabled' : ''}>
        <span class="switch-track"><span class="switch-thumb"></span></span><span>${on ? 'Measuring on' : 'Measuring off'}</span>
      </button>
    </div>
  </section>`
}
