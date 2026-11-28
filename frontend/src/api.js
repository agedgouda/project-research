// Thin wrapper over the internal (session-cookie) API.

export class UnauthorizedError extends Error {}

async function request(method, path, body) {
  const res = await fetch(path, {
    method,
    credentials: 'same-origin',
    headers: body ? { 'Content-Type': 'application/json' } : {},
    body: body ? JSON.stringify(body) : undefined,
  })
  if (res.status === 401) {
    if (!path.startsWith('/auth/')) window.location.assign('/login')
    throw new UnauthorizedError('Not signed in')
  }
  if (!res.ok) {
    let message = `${res.status} ${res.statusText}`
    try {
      const data = await res.json()
      if (data && (data.description || data.error)) message = data.description || data.error
    } catch {
      /* not JSON */
    }
    throw new Error(message)
  }
  const text = await res.text()
  return text ? JSON.parse(text) : null
}

function query(params) {
  const q = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) {
    if (v !== '' && v !== null && v !== undefined) q.set(k, v)
  }
  const s = q.toString()
  return s ? `?${s}` : ''
}

export const api = {
  async me() {
    try {
      await request('GET', '/auth/me')
      return true
    } catch {
      return false
    }
  },
  login: (password) => request('POST', '/auth/login', { password }),
  logout: () => request('POST', '/auth/logout'),
  listSummaries: (params) => request('GET', `/internal/summaries${query(params)}`),
  getSummary: (id) => request('GET', `/internal/summaries/${id}`),
  meta: () => request('GET', '/internal/meta'),
  trends: (params) => request('GET', `/internal/trends${query(params)}`),
  runFetch: () => request('POST', '/internal/fetch'),
  prompts: () => request('GET', '/internal/prompts'),
  savePrompt: (key, body) => request('PUT', `/internal/prompts/${encodeURIComponent(key)}`, { body }),
  resetPrompt: (key) => request('DELETE', `/internal/prompts/${encodeURIComponent(key)}`),
}
