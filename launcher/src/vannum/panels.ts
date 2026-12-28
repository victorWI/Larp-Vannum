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
  ['Back up and check two settings', 'Press “Back up saves now” on Play. In Settings, Video memory should show Texture memory at 2.4 GB and Smoothness should show Frame generation off.'],
  ['Turn on the test run', 'Use the switch here, then start the game from this launcher as usual.'],
  ['Play normally for 15 minutes', 'Drive through the city in daylight and at night. The launcher switches smooth frame pacing and the translator count by turns every few seconds and logs how even your frames were with each.'],
  ['Open the map and the phone twice', 'Wait until each has fully loaded, then close it. Late or frozen loads show up in the log.'],
  ['Stand in a busy street and start the light test', 'Press F12, or open F10 › Vannum › Light test › Start and close F10. It tries each light setting for a few seconds and takes a picture of each. Stand still until it says it is done (about four minutes).'],
  ['Drive fast for two minutes', 'Late textures and long frames are counted while you drive.'],
  ['Close the game and collect the logs', 'Press the button below. It makes vannum-logs.zip on your desktop, without your Windows user name. Send it in the chat.'],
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
    <p class="vcard-text">One session gathers everything: frame times and how even they are, frame pacing on and off, the card's time per program, video memory every ten seconds, late textures, long-frame causes, the disk cache and your PC's facts. It costs a few percent fps while on.</p>
    <ol class="steps">${STEPS.map(([head, text], i) => `<li class="step"><span class="step-n">${i + 1}</span><div><strong>${esc(head)}</strong><p>${esc(text)}</p></div></li>`).join('')}</ol>
    <div class="vcard-actions">
      <button type="button" class="btn primary" data-vannum="collect-logs"${state.logsBusy ? ' disabled' : ''}>${state.logsBusy ? 'Collecting…' : 'Collect logs'}</button>
      ${state.logsZip ? `<button type="button" class="btn ghost" data-vannum="open-zip">Show the zip</button><span class="vcard-aside">${esc(state.logsZip)}</span>` : ''}
    </div>
  </section>`
}
