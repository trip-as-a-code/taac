// Which address shows the page in the account's language.

/**
 * Where to go for the page in `wanted`, or null to stay: a page shown in
 * every language (the 404) stays, and so does one whose link for `wanted`
 * is this same address, or it would reload itself forever.
 */
export function accountLanguageTarget(
  page: { lang: string; anyLang: boolean; href: string },
  wanted: string,
  link: string | undefined,
): string | null {
  if (page.anyLang || page.lang === wanted || !link) return null
  const there = new URL(link, page.href)
  return there.pathname === new URL(page.href).pathname ? null : there.href
}
