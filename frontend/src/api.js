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
  placeSummary: (id, categories) => request('PUT', `/internal/summaries/${id}/categories`, { categories }),
  deleteSummaries: (ids) => request('POST', '/internal/summaries/bulk-delete', { ids }),
  deleteSummary: (id) => request('DELETE', `/internal/summaries/${id}`),
  meta: () => request('GET', '/internal/meta'),
  trends: (params) => request('GET', `/internal/trends${query(params)}`),
  status: () => request('GET', '/internal/status'),
  dismissStatus: (key) => request('POST', '/internal/status/dismiss', { key }),
  runFetch: () => request('POST', '/internal/fetch'),
  prompts: (topicId) => request('GET', `/internal/topics/${topicId}/prompts`),
  savePrompt: (topicId, key, body) =>
    request('PUT', `/internal/topics/${topicId}/prompts/${encodeURIComponent(key)}`, { body }),
  resetPrompt: (topicId, key) =>
    request('DELETE', `/internal/topics/${topicId}/prompts/${encodeURIComponent(key)}`),
  topics: () => request('GET', '/internal/topics'),
  getTopic: (id) => request('GET', `/internal/topics/${id}`),
  createTopic: (topic) => request('POST', '/internal/topics', topic),
  updateTopic: (id, topic) => request('PUT', `/internal/topics/${id}`, topic),
  addCategory: (id, category) => request('POST', `/internal/topics/${id}/categories`, category),
  editCategory: (id, key, category) =>
    request('PUT', `/internal/topics/${id}/categories/${encodeURIComponent(key)}`, category),
  dropCategory: (id, key) =>
    request('DELETE', `/internal/topics/${id}/categories/${encodeURIComponent(key)}`),
  rebuildCategories: (id) => request('POST', `/internal/topics/${id}/rebuild-categories`),
  mergeCategory: (id, key, into) =>
    request('POST', `/internal/topics/${id}/categories/${encodeURIComponent(key)}/merge`, { into }),
}
