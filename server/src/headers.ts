/** Security, indexing and caching headers, applied to every response in one place. */

export const CONTENT_SECURITY_POLICY = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob: https:",
  "font-src 'self' data:",
  "connect-src 'self' https://tiles.openfreemap.org",
  "worker-src 'self' blob:",
  "child-src 'self' blob:",
  "manifest-src 'self'",
  "frame-ancestors 'none'",
  "base-uri 'self'",
  "form-action 'self'",
].join('; ')

export interface HeaderOptions {
  https: boolean
  noindex: boolean
  path: string
  /** This response was served under some password. */
  underProtection: boolean
}

export function secureResponse(response: Response, options: HeaderOptions): Response {
  const secured = new Response(response.body, response)
  const headers = secured.headers
  headers.set('Content-Security-Policy', CONTENT_SECURITY_POLICY)
  headers.set('X-Content-Type-Options', 'nosniff')
  headers.set('Referrer-Policy', 'strict-origin-when-cross-origin')
  headers.set('X-Frame-Options', 'DENY')
  headers.set('Cross-Origin-Opener-Policy', 'same-origin')
  headers.set('Permissions-Policy', 'camera=(), microphone=(), geolocation=(self)')
  if (options.https) headers.set('Strict-Transport-Security', 'max-age=31536000; includeSubDomains')
  if (options.noindex) headers.set('X-Robots-Tag', 'noindex, nofollow')

  // Hashed build assets never change under the same name, and hold the app's
  // own code, never a trip (the build puts trips in the pages only). Public,
  // so a CDN in front keeps them near people far from the server.
  if (options.path.startsWith('/_astro/') && response.ok) {
    headers.set('Cache-Control', 'public, max-age=31536000, immutable')
  } else if (/^\/(favicon\.svg|icons\/)/.test(options.path) && response.ok) {
    headers.set('Cache-Control', 'public, max-age=86400')
  } else if (
    options.underProtection &&
    (headers.get('Content-Type')?.includes('text/html') || options.path.endsWith('.kdbx'))
  ) {
    headers.set('Cache-Control', 'private, no-cache')
  }
  return secured
}

export function robotsTxt(noindex: boolean): string {
  return noindex ? 'User-agent: *\nDisallow: /\n' : 'User-agent: *\nAllow: /\n'
}
