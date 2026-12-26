// Larp-Vannum's parts of the Settings page: the Vannum switches (the same as F10 > Vannum)
// and the list of settings ranked for this PC.

import { launchFields } from '../controls'
import { renderFieldByKey } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { IMPACT, LEVEL_TEXT, ranked } from './impact'
import { pc } from './store'

function vannumRow(key: string): string {
  const s = state.vannumSwitches?.find(x => x.key === key)
  if (!s) return ''
  const label = s.label.charAt(0).toUpperCase() + s.label.slice(1)
  const current = s.value
  const buttons = s.choices.map(([value, name]) => `<button type="button" class="seg-btn" role="radio"
      aria-checked="${value === current}" tabindex="${value === current ? 0 : -1}"
      data-vannum-key="${esc(s.key)}" data-vannum-value="${esc(value)}">${esc(name)}</button>`).join('')
  return `<div class="setting-row vannum-row${s.chosen ? ' is-modified' : ''}" data-row-key="vannum:${esc(s.key)}">
    <div class="setting-info">
      <div class="setting-label-row">
        <span class="setting-label">${esc(label)}</span>
        <span class="v-tag">${s.live ? 'F10: changes at once' : 'next start'}</span>
      </div>
      <p class="setting-desc">${esc(s.about)}${current ? '' : ' Now: the game decides.'}</p>
    </div>
    <div class="setting-control-cell"><div class="segmented" role="radiogroup" aria-label="${esc(label)}">${buttons}</div></div>
  </div>`
}

export function renderVannumSection(): string {
  if (state.vannumError) {
    return `<div class="experimental-warning" role="note"><strong>Vannum switches</strong> ${esc(state.vannumError)}</div>`
  }
  if (!state.vannumSwitches) return `<p class="vcard-text">Reading the Vannum switches…</p>`
  const [master, ...rest] = state.vannumSwitches
  const groups: [string, (k: string) => boolean][] = [
    ['Speed', k => ['LARP_LIGHT_PROGRAMS', 'LARP_AUTO_DETAIL', 'LARP_RT_SPREAD_UPDATES', 'LARP_HEAP_DIRECT', 'LARP_THIN_STREAM_YIELD'].includes(k)],
    ['Video memory and textures', k => ['stream_budget', 'LARP_STREAM_STEADY', 'LARP_STREAM_ROOM', 'LARP_ALIAS_OVERLAP_LIMIT', 'LARP_COPY_CAP_MB', 'LARP_RESIDENCY_PRIORITY', 'LARP_ALIAS_KEEP_HEAP', 'LARP_PRELOAD_NO_DEPTH'].includes(k)],
  ]
  const used = new Set<string>()
  const block = (name: string, keys: string[]): string => keys.length
    ? `<div class="adv-section"><h3 class="adv-section-title">${esc(name)}</h3><div class="flat-rows">${keys.map(vannumRow).join('')}</div></div>` : ''
  const body = groups.map(([name, test]) => {
    const keys = rest.map(s => s.key).filter(test)
    keys.forEach(k => used.add(k))
    return block(name, keys)
  }).join('') + block('Picture', rest.map(s => s.key).filter(k => !used.has(k)))
  const chosen = state.vannumSwitches.filter(s => s.chosen).length
  return `<div class="vannum-intro">
      <p>The same switches as <strong>F10 &gt; Vannum</strong> in the game, saved in <code>vannum-choices.ini</code>. They apply at the next start; the ones marked “F10: changes at once” you can also try live in the game.</p>
      <button type="button" class="btn sm ghost" data-vannum="reset-switches"${chosen ? '' : ' disabled'}>Back to recommended${chosen ? ` (${chosen} changed)` : ''}</button>
    </div>
    <div class="flat-rows">${master ? vannumRow(master.key) : ''}</div>
    ${body}`
}

/** Every rated setting that can be changed here, most important for this PC first. */
export function renderForYouSection(): string {
  const read = pc()
  if (!read) return '<p class="vcard-text">Reading your PC…</p>'
  const keys = Object.keys(IMPACT).filter(key => key.startsWith('vannum:')
    ? key !== 'vannum:LARP_VANNUM' && !!state.vannumSwitches?.some(s => s.key === key.slice(7))
    : state.definitions.has(key) || launchFields.some(f => f.key === key))
  const list = ranked(keys, read)
  const sections: [string, typeof list][] = [
    ['Big for your PC', list.filter(x => x.p.level === 'big')],
    ['Noticeable', list.filter(x => x.p.level === 'some')],
    ['Small or no speed effect', list.filter(x => x.p.level === 'small' || x.p.level === 'none')],
  ]
  return `<div class="foryou-intro">
      <p>${esc(read.verdict)}</p>
      <p class="foryou-legend">
        <span class="imp-m" data-m="fps"><i class="on"></i><i class="on"></i><i></i><b>fps</b></span><span>speed</span>
        <span class="imp-m" data-m="mem"><i class="on"></i><i></i><i></i><b>mem</b></span><span>video memory</span>
        <span class="imp-m" data-m="look"><i class="on"></i><i class="on"></i><i class="on"></i><b>look</b></span><span>picture</span>
        <span>· the label beside them weighs these for your parts</span></p>
    </div>` + sections.map(([name, rows]) => rows.length ? `<div class="adv-section foryou-group">
      <h3 class="adv-section-title">${esc(name)} <small>${rows.length}</small></h3>
      <div class="flat-rows">${rows.map(({ key }) => key.startsWith('vannum:') ? vannumRow(key.slice(7)) : renderFieldByKey(key)).join('')}</div>
    </div>` : '').join('') + `<p class="foryou-foot">Settings marked “${LEVEL_TEXT.na}” are hidden here. Ratings are estimates from the parts' names and our measurements, not a benchmark of your PC.</p>`
}
