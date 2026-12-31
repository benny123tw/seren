/** Moves the focus through a menu's buttons, around at both ends. */
export function walk(box: HTMLElement, by: 1 | -1) {
  const all = [...box.querySelectorAll('button')]
  const at = all.indexOf(document.activeElement as HTMLButtonElement)
  all[at < 0 && by < 0 ? all.length - 1 : (at + by + all.length) % all.length].focus()
}
