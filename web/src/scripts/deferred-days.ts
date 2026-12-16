// The itinerary leaves days off screen unlaid (`content-visibility`), each
// holding a guessed height until it comes near, so a long trip's page opens
// fast. When a day above the view gets its real height, the page must not move
// under the reader: Chrome shifts the scroll to make up for it, Safari doesn't,
// and a page can't ask which it has. So once the page is open, every day is laid
// out bit by bit from the top, and a link to a day lays out whatever is still
// left before it first.

const DAY = '[data-day-section]'
const LAID = 'data-laid-out'
const SLICE_MS = 8

let cleanup: (() => void) | undefined

/** Lays out every day before `target` and the one it is in. */
export function layOutUpTo(target: Element | null) {
  if (!target) return
  for (const day of document.querySelectorAll<HTMLElement>(DAY)) {
    if (day !== target && !(target.compareDocumentPosition(day) & Node.DOCUMENT_POSITION_PRECEDING)) break
    day.setAttribute(LAID, '')
  }
}

/**
 * Lays out the days from the top while the browser is idle, or where it can't
 * say, a few milliseconds' worth a frame; so the page keeps scrolling meanwhile
 * and a tap soon after it opens finds them done.
 */
export function setupDeferredDays() {
  cleanup?.()
  const left = [...document.querySelectorAll<HTMLElement>(DAY)]
  let idle = 0
  let frame = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const step = (deadline?: IdleDeadline) => {
    const start = performance.now()
    const more = () => (deadline ? deadline.timeRemaining() > 0 : performance.now() - start < SLICE_MS)
    do {
      const day = left.shift()
      if (!day || day.hasAttribute(LAID)) continue
      day.setAttribute(LAID, '')
      void day.offsetHeight
    } while (left.length && more())
    if (left.length) next()
  }
  // Right after a frame is drawn, so a slice never holds one back.
  const next =
    'requestIdleCallback' in window
      ? () => (idle = requestIdleCallback(step))
      : () => (frame = requestAnimationFrame(() => (timer = setTimeout(step))))
  next()
  cleanup = () => {
    if (idle) cancelIdleCallback(idle)
    cancelAnimationFrame(frame)
    clearTimeout(timer)
  }
}

/** Same-page links lay out the way to their target before the browser jumps to it. */
export function watchDayLinks() {
  document.addEventListener(
    'click',
    (event) => {
      const link = (event.target as Element).closest<HTMLAnchorElement>('a[href^="#"]')
      const id = link?.getAttribute('href')?.slice(1)
      if (id) layOutUpTo(document.getElementById(decodeURIComponent(id)))
    },
    { capture: true },
  )
}
