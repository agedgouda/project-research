// A category's name from the topic's categories; "other" when none fits.
export function categoryLabel(topic, key) {
  if (key === 'other') return 'Other'
  const c = topic?.categories?.find((c) => c.key === key)
  return c ? c.name : key
}

export const SOURCE_NAMES = {
  reddit: 'Reddit',
  hackernews: 'Hacker News',
  bluesky: 'Bluesky',
  github: 'GitHub',
  feeds: 'Feeds (RSS)',
  inspections: 'Food inspections',
}

export const SOURCE_LABELS = {
  reddit: 'Reddit',
  hackernews: 'Hacker News',
  bluesky: 'Bluesky',
  github: 'GitHub',
  feeds: 'Feeds (RSS)',
  inspections: 'Food inspections',
}

const GITHUB_COMMUNITIES = {
  issues: 'Issues',
  discussions: 'Discussions',
}

const HN_COMMUNITIES = {
  ask: 'Ask HN',
  show: 'Show HN',
  stories: 'Stories',
  comments: 'Comments',
}

export function sourceLabel(source) {
  return SOURCE_LABELS[source] || source
}

// How a community is usually written on its site, e.g. r/agency on Reddit.
export function communityLabel(source, community) {
  if (source === 'reddit') return `r/${community}`
  if (source === 'hackernews') return HN_COMMUNITIES[community] || community
  if (source === 'bluesky') return `"${community}"`
  if (source === 'github') return GITHUB_COMMUNITIES[community] || community
  return community
}

export const SEGMENT_LABELS = {
  agency: 'Agency',
  freelance: 'Freelance',
  small_company: 'Small company',
  other: 'Other',
  unknown: 'Unknown',
}

export const TEAM_SIZE_LABELS = {
  solo: 'Solo',
  '2-10': '2–10',
  '11-50': '11–50',
  '51+': '51+',
  unknown: 'Unknown',
}

export function formatDate(iso) {
  if (!iso) return '—'
  const d = new Date(iso)
  return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
}

export function formatDateTime(iso) {
  if (!iso) return '—'
  return new Date(iso).toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  })
}

export function timeAgo(iso) {
  if (!iso) return '—'
  const seconds = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000)
  const units = [
    ['year', 31536000],
    ['month', 2592000],
    ['day', 86400],
    ['hour', 3600],
    ['minute', 60],
  ]
  for (const [name, size] of units) {
    const n = Math.floor(seconds / size)
    if (n >= 1) return `${n} ${name}${n === 1 ? '' : 's'} ago`
  }
  return 'just now'
}

export function scoreClass(score) {
  if (score >= 8) return 'score-high'
  if (score >= 5) return 'score-mid'
  return 'score-low'
}

export function snippet(text, n = 140) {
  if (!text) return ''
  const t = text.replace(/\s+/g, ' ').trim()
  return t.length > n ? `${t.slice(0, n)}…` : t
}
