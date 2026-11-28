// Shows a trip's secrets where the page names them (`[data-secret]`,
// `[data-secret-files]`), from its sources in order: what the server holds for
// you, then the KeePass vaults open in this tab. Neither knows about the other;
// a value is the first source's to have it.

import { me } from '@/scripts/session'
import { closeOnBackdrop } from '@/scripts/sheet'
import { entryOf, isOpen, lockAll, restore, unlock, vaultEvents, type SourceInfo } from '@/scripts/vault'

/** What the server holds for you, by trip; fetched again on each page, offline from the service worker's copy. */
const held = new Map<string, Record<string, string>>()
const blobUrls: string[] = []

interface Context {
  root: HTMLElement
  slug: string
  /** The sources you may read on this trip, in order. */
  mine: SourceInfo[]
  login: string | null
}

function valueOf(ctx: Context, name: string): string | null {
  for (const source of ctx.mine) {
    const value = source.kind === 'server' ? held.get(ctx.slug)?.[name] : (entryOf(name, [source])?.value ?? undefined)
    if (value) return value
  }
  return null
}

/** A vault you may open is still closed, so a value of yours may be in it. */
function lockedFor(ctx: Context, el: HTMLElement): boolean {
  const people = el.dataset.secretFor?.split(' ').filter(Boolean) ?? []
  const yours = ctx.login !== null && (people.length === 0 || people.includes(ctx.login))
  return yours && ctx.mine.some((s) => s.kind === 'kdbx' && !isOpen(s.id))
}

function mimeOf(name: string): string {
  const ext = name.toLowerCase().split('.').pop()
  const types: Record<string, string> = {
    pdf: 'application/pdf',
    png: 'image/png',
    jpg: 'image/jpeg',
    jpeg: 'image/jpeg',
    webp: 'image/webp',
    txt: 'text/plain; charset=utf-8',
  }
  return types[ext ?? ''] ?? 'application/octet-stream'
}

function openFile(name: string, bytes: Uint8Array) {
  const url = URL.createObjectURL(new Blob([bytes.slice()], { type: mimeOf(name) }))
  blobUrls.push(url)
  if (!window.open(url, '_blank', 'noopener')) {
    const a = document.createElement('a')
    a.href = url
    a.download = name
    a.click()
  }
}

function render(ctx: Context) {
  for (const el of document.querySelectorAll<HTMLElement>('[data-secret]')) {
    const value = valueOf(ctx, el.dataset.secret!)
    const shown = el.querySelector<HTMLButtonElement>('[data-secret-value]')!
    const copy = el.querySelector<HTMLButtonElement>('[data-secret-copy]')
    el.dataset.state = value ? 'shown' : lockedFor(ctx, el) ? 'locked' : 'hidden'
    shown.textContent = value ?? el.dataset.mask ?? '••••••'
    shown.disabled = el.dataset.state === 'hidden'
    shown.title = el.dataset.state === 'locked' ? (ctx.root.dataset.lockedHint ?? '') : ''
    if (copy) copy.hidden = !value
  }
  for (const el of document.querySelectorAll<HTMLElement>('[data-secret-files]')) {
    const entry = entryOf(
      el.dataset.secretFiles!,
      ctx.mine.filter((s) => s.kind === 'kdbx'),
    )
    const wanted = el.dataset.file
    const files = Object.entries(entry?.attachments ?? {}).filter(([name]) => !wanted || name === wanted)
    const list = el.querySelector<HTMLElement>('[data-secret-file-list]')!
    const prompt = el.querySelector<HTMLButtonElement>('[data-secret-value]')!
    el.dataset.state = files.length ? 'shown' : lockedFor(ctx, el) ? 'locked' : 'hidden'
    prompt.hidden = files.length > 0
    prompt.disabled = el.dataset.state === 'hidden'
    list.replaceChildren(
      ...files.map(([name, bytes]) => {
        const chip = document.createElement('button')
        chip.type = 'button'
        chip.className = 'secret-file'
        chip.textContent = name
        chip.addEventListener('click', () => openFile(name, bytes))
        return chip
      }),
    )
  }
  const anyVault = ctx.mine.some((s) => s.kind === 'kdbx')
  const control = ctx.root.querySelector<HTMLElement>('[data-vault-open]')
  if (control) control.hidden = !anyVault
  ctx.root.toggleAttribute(
    'data-unlocked',
    ctx.mine.some((s) => s.kind === 'kdbx' && isOpen(s.id)),
  )
}

function setupDialog(ctx: Context) {
  const dialog = ctx.root.querySelector<HTMLDialogElement>('[data-vault-dialog]')
  const form = ctx.root.querySelector<HTMLFormElement>('[data-vault-form]')
  if (!dialog || !form) return
  const vaults = ctx.mine.filter((s) => s.kind === 'kdbx')
  const select = form.querySelector<HTMLSelectElement>('[data-vault-select]')!
  const password = form.querySelector<HTMLInputElement>('input[name="password"]')!
  const remember = form.querySelector<HTMLInputElement>('input[name="remember"]')!
  const error = form.querySelector<HTMLElement>('[data-vault-error]')!
  const submit = form.querySelector<HTMLButtonElement>('button[type="submit"]')!
  const lock = ctx.root.querySelector<HTMLButtonElement>('[data-vault-lock]')!
  const status = ctx.root.querySelector<HTMLElement>('[data-vault-status]')!
  // A locked secret opens the sheet too, and on a phone the menu it sits in
  // is folded away: a sheet inside it would block the page unseen.
  document.body.append(dialog)

  const refresh = () => {
    const closed = vaults.filter((v) => !isOpen(v.id))
    select.replaceChildren(...closed.map((v) => new Option(v.label, v.id)))
    select.closest('label')!.hidden = closed.length < 2
    form.hidden = closed.length === 0
    lock.hidden = closed.length === vaults.length
    status.replaceChildren(
      ...vaults.map((v) => {
        const li = document.createElement('li')
        li.dataset.state = isOpen(v.id) ? 'open' : 'locked'
        li.textContent = `${v.label} · ${isOpen(v.id) ? ctx.root.dataset.openLabel : ctx.root.dataset.lockedLabel}`
        return li
      }),
    )
  }
  const show = () => {
    refresh()
    error.hidden = true
    dialog.showModal()
    if (!form.hidden) password.focus()
  }

  ctx.root.querySelector('[data-vault-open]')?.addEventListener('click', show)
  ctx.root.querySelector('[data-vault-close]')?.addEventListener('click', () => dialog.close())
  closeOnBackdrop(dialog)
  for (const el of document.querySelectorAll<HTMLElement>('[data-secret], [data-secret-files]'))
    el.querySelector('[data-secret-value]')?.addEventListener('click', () => {
      if (el.dataset.state === 'locked') show()
    })
  for (const el of document.querySelectorAll<HTMLElement>('[data-secret]'))
    el.querySelector('[data-secret-copy]')?.addEventListener('click', async (event) => {
      const button = event.currentTarget as HTMLButtonElement
      const value = valueOf(ctx, el.dataset.secret!)
      if (!value) return
      await navigator.clipboard.writeText(value).catch(() => undefined)
      button.dataset.copied = ''
      setTimeout(() => delete button.dataset.copied, 1500)
    })
  lock.addEventListener('click', async () => {
    await lockAll()
    for (const url of blobUrls.splice(0)) URL.revokeObjectURL(url)
    dialog.close()
  })
  form.addEventListener('submit', async (event) => {
    event.preventDefault()
    const source = vaults.find((v) => v.id === select.value)
    if (!source || !password.value) return
    error.hidden = true
    submit.disabled = true
    try {
      await unlock(source, password.value, vaults, remember.checked)
      password.value = ''
      if (vaults.every((v) => isOpen(v.id))) dialog.close()
      else refresh()
    } catch {
      error.hidden = false
    } finally {
      submit.disabled = false
    }
  })
}

export async function setupSecrets() {
  const root = document.querySelector<HTMLElement>('[data-secrets-root]')
  if (!root) return
  const sources = JSON.parse(root.dataset.sources ?? '[]') as SourceInfo[]
  const login = (await me())?.login?.toLowerCase() ?? null
  const ctx: Context = {
    root,
    slug: root.dataset.slug!,
    mine: sources.filter((s) => login !== null && s.readers.includes(login)),
    login,
  }
  setupDialog(ctx)
  render(ctx)
  const redraw = () => render(ctx)
  vaultEvents.addEventListener('change', redraw)
  document.addEventListener('astro:before-swap', () => vaultEvents.removeEventListener('change', redraw), {
    once: true,
  })

  if (ctx.mine.some((s) => s.kind === 'server')) {
    const response = await fetch(`/api/trips/${encodeURIComponent(ctx.slug)}/secrets`).catch(() => null)
    if (response?.ok) held.set(ctx.slug, ((await response.json()) as { values: Record<string, string> }).values)
    render(ctx)
  }
  await restore(ctx.mine)
}

/** Signing out: nothing of anyone's stays behind. */
export async function forgetSecrets() {
  held.clear()
  for (const url of blobUrls.splice(0)) URL.revokeObjectURL(url)
  await lockAll()
}
