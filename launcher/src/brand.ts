// Larp-Vannum's mark: the V cut by two speed lines, as in icons/icon.png.
// Drawn inline so it stays sharp at any size and needs no extra file.
export function mark(id: string, className = ''): string {
  return `<svg class="${className}" viewBox="186 246 652 558" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id="${id}-fill" x1="0" y1="250" x2="0" y2="800" gradientUnits="userSpaceOnUse">
        <stop offset="0" stop-color="#ff7a59"/><stop offset="1" stop-color="#925cff"/>
      </linearGradient>
      <mask id="${id}-cut" maskUnits="userSpaceOnUse" x="140" y="200" width="760" height="660">
        <path fill="#fff" d="M140 200h760v660H140z"/>
        <path fill="#000" d="M150 418 880 372v24L150 442zM150 546 880 500v24L150 570z"/>
      </mask>
    </defs>
    <path mask="url(#${id}-cut)" fill="url(#${id}-fill)" d="M190 250h160l162 390 162-390h160L585 800H439z"/>
  </svg>`
}
