// Larp-Vannum panels on the Saves page (the backup folder) and the Test & logs page (a
// guided test run and the logs zip).

import { formatBytes } from '../render'
import { state } from '../state'
import { esc } from '../ui'

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

export function renderBackupFolder(): string {
  const list = state.extraBackups
  const busy = state.extraBusy || !!state.process?.active
  const rows = (list ?? []).map(b => `
    <li class="bk-row">
      <span class="bk-dot" aria-hidden="true"></span>
      <span class="bk-name">${esc(when(b.created))}</span>
      <span class="bk-meta">${b.slots} saves · ${esc(formatBytes(b.bytes))}</span>
      <span class="bk-actions">
        <button type="button" class="btn sm ghost" data-vannum="open-backup" data-name="${esc(b.name)}">Open</button>
        <button type="button" class="btn sm" data-vannum="restore-backup" data-name="${esc(b.name)}"${busy ? ' disabled' : ''}>Restore</button>
      </span>
    </li>`).join('')
  return `<section class="vcard bk-card" aria-labelledby="bk-title">
    <div class="vcard-head">
      <h2 class="vcard-title" id="bk-title">Your backup folder</h2>
      <span class="vcard-aside">${list ? `${list.length} ${list.length === 1 ? 'copy' : 'copies'}` : ''}</span>
    </div>
    <p class="vcard-text">A full copy of your saves in <code>save-backups</code> beside the launcher, named by date. The launcher never deletes these, and they stay if the data folder goes. Restoring one keeps an automatic backup of the saves it replaces.</p>
    <div class="vcard-actions">
      <button type="button" class="btn primary" data-vannum="backup-now"${state.extraBusy ? ' disabled' : ''}>${state.extraBusy ? 'Backing up…' : 'Back up saves now'}</button>
      <button type="button" class="btn ghost" data-vannum="open-backups">Open backup folder</button>
    </div>
    ${list?.length ? `<ol class="bk-list">${rows}</ol>` : list ? '<p class="vcard-text muted">No copies yet.</p>' : ''}
  </section>`
}

const STEPS: [string, string][] = [
  ['Back up and get ready', 'Press “Back up saves now” on Play. Pick one drive of about five minutes through busy streets that you can repeat exactly, for example a loop of blocks downtown.'],
  ['Turn on the test run', 'Use the switch here. The game will start three times, each a little differently: round A, B and C.'],
  ['Round A: start the game and drive the loop', 'Start from this launcher, load your save, wait 30 seconds after the world appears, then drive your loop once. Then open the map and the phone once each.'],
  ['Stand in a busy street and run the light test', 'Press F12 (or F10 › Vannum › Light test › Start) and stand still until it says it is done, about four minutes. Then close the game.'],
  ['Rounds B and C: the same again', 'Start the game again and do the same drive, map, phone and light test: that is round B. Then once more for round C. Tell me if anything looks wrong in B or C (glitches, vanishing cars, crashes).'],
  ['Collect the logs', 'Close the game, then press the button below. It makes vannum-logs.zip on your desktop, without your Windows user name. Send it in the chat.'],
]

export function renderTestPanel(): string {
  const on = state.measuring === true
  return `<section class="vcard test-panel${on ? ' is-on' : ''}" aria-labelledby="tp-title">
    <div class="vcard-head">
      <h2 class="vcard-title" id="tp-title">Test run</h2>
      <button type="button" class="switch-btn" role="switch" aria-checked="${on}" data-vannum="measure-toggle"${state.measuring === undefined ? ' disabled' : ''}>
        <span class="switch-track"><span class="switch-thumb"></span></span><span>${on ? 'Measuring on' : 'Measuring off'}</span>
      </button>
    </div>
    <p class="vcard-text">Three starts of the game, each a little differently, with frame times, the card's time per program, where the game's threads wait, how busy each kind of thread keeps the processor, video memory, late textures and your PC's facts. It costs a few percent fps while on.</p>
    ${on ? `<p class="vcard-text"><b>Next start: round ${'ABC'[state.measureStarts % 3]}</b> of 3${state.measureStarts >= 3 ? ' (all three done; collect the logs)' : ''}.</p>` : ''}
    <ol class="steps">${STEPS.map(([head, text], i) => `<li class="step"><span class="step-n">${i + 1}</span><div><strong>${esc(head)}</strong><p>${esc(text)}</p></div></li>`).join('')}</ol>
    <div class="vcard-actions">
      <button type="button" class="btn primary" data-vannum="collect-logs"${state.logsBusy ? ' disabled' : ''}>${state.logsBusy ? 'Collecting…' : 'Collect logs'}</button>
      ${state.logsZip ? `<button type="button" class="btn ghost" data-vannum="open-zip">Show the zip</button><span class="vcard-aside">${esc(state.logsZip)}</span>` : ''}
    </div>
  </section>`
}
