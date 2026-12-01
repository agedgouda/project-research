<script setup>
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { api } from '../api.js'
import { formatDate, SOURCE_NAMES } from '../format.js'

// One topic's settings: name, on/off, sources, subreddits, keywords, and its
// categories. With no topic it is the form for a new one. Categories are
// added automatically from the data; edits here always win and apply going
// forward (a merge also moves existing summaries). A rebuild replaces the
// automatic ones and re-sorts the summaries nobody placed by hand.
const props = defineProps({
  topic: { type: Object, default: null },
  sources: { type: Array, required: true },
})
const emit = defineEmits(['saved'])

const NEW_DAYS = 7
const form = reactive({ name: '', enabled: true, sources: [], subreddits: '', feeds: '', inspections: '', keywords: '' })
const saving = ref(false)
const message = ref('')
const error = ref('')

const selected = computed(() => props.topic)
const active = computed(() => (selected.value?.categories || []).filter((c) => c.active))
const dropped = computed(() => (selected.value?.categories || []).filter((c) => !c.active))

function lines(text) {
  return text
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
}

function fill(topic) {
  form.name = topic?.name ?? ''
  form.enabled = topic?.enabled ?? true
  form.sources = topic ? [...topic.sources] : ['hackernews']
  form.subreddits = topic ? topic.subreddits.join('\n') : ''
  form.feeds = topic ? topic.feeds.join('\n') : ''
  form.inspections = topic ? topic.inspections.join('\n') : ''
  form.keywords = topic ? topic.keywords.join('\n') : ''
  message.value = ''
  error.value = ''
}

// Refill only when a different topic is shown, so "Saved" stays visible.
watch(() => props.topic?.id, () => fill(props.topic), { immediate: true })

async function save() {
  saving.value = true
  message.value = ''
  error.value = ''
  const body = {
    name: form.name,
    enabled: form.enabled,
    sources: form.sources,
    subreddits: lines(form.subreddits),
    feeds: lines(form.feeds),
    inspections: lines(form.inspections),
    keywords: lines(form.keywords),
  }
  try {
    const saved = selected.value
      ? await api.updateTopic(selected.value.id, body)
      : await api.createTopic(body)
    emit('saved', saved)
    message.value = 'Saved'
  } catch (e) {
    error.value = e.message
  } finally {
    saving.value = false
  }
}

// ---- categories ---------------------------------------------------------

const editing = ref(null)
const draft = reactive({ name: '', definition: '' })
const adding = reactive({ name: '', definition: '' })
const mergeInto = reactive({})
const catError = ref('')

function isNew(c) {
  return c.origin === 'auto' && Date.now() - new Date(c.created_at).getTime() < NEW_DAYS * 86400000
}

function startEdit(c) {
  editing.value = c.key
  draft.name = c.name
  draft.definition = c.definition
  catError.value = ''
}

async function catAction(fn) {
  catError.value = ''
  try {
    const saved = await fn()
    emit('saved', saved)
    return true
  } catch (e) {
    catError.value = e.message
    return false
  }
}

async function saveEdit(c) {
  const ok = await catAction(() => api.editCategory(selected.value.id, c.key, { ...draft }))
  if (ok) editing.value = null
}

const drop = (c) => catAction(() => api.dropCategory(selected.value.id, c.key))
const restore = (c) =>
  catAction(() =>
    api.editCategory(selected.value.id, c.key, { name: c.name, definition: c.definition }),
  )
const merge = (c) => catAction(() => api.mergeCategory(selected.value.id, c.key, mergeInto[c.key]))

// ---- rebuild ------------------------------------------------------------

const POLL_MS = 4000
const asking = ref(false)
const starting = ref(false)
const rebuild = computed(() => selected.value?.rebuild)
const rebuilding = computed(() => rebuild.value?.state === 'running')
let askTimer
let pollTimer

// The first click only asks; the second starts the rebuild.
async function rebuildClick() {
  clearTimeout(askTimer)
  if (!asking.value) {
    asking.value = true
    askTimer = setTimeout(() => (asking.value = false), 6000)
    return
  }
  asking.value = false
  starting.value = true
  await catAction(() => api.rebuildCategories(selected.value.id))
  starting.value = false
}

// While a rebuild runs, check on it until it finishes.
watch(
  () => [props.topic?.id, rebuilding.value],
  ([id, running]) => {
    clearTimeout(pollTimer)
    if (running) pollTimer = setTimeout(() => poll(id), POLL_MS)
  },
  { immediate: true },
)

async function poll(id) {
  try {
    const topic = await api.getTopic(id)
    if (gone || props.topic?.id !== id) return
    emit('saved', topic)
    if (topic.rebuild?.state !== 'running') return
  } catch {
    /* try again */
  }
  if (!gone && props.topic?.id === id) pollTimer = setTimeout(() => poll(id), POLL_MS)
}

let gone = false
onBeforeUnmount(() => {
  gone = true
  clearTimeout(askTimer)
  clearTimeout(pollTimer)
})

async function add() {
  const ok = await catAction(() => api.addCategory(selected.value.id, { ...adding }))
  if (ok) {
    adding.name = ''
    adding.definition = ''
  }
}
</script>

<template>
  <div>
      <section class="card topic-form">
        <h2>{{ selected ? 'Topic' : 'New topic' }}</h2>
        <label class="field">
          Name
          <input v-model="form.name" maxlength="100" placeholder="e.g. CRM tools too complex" />
        </label>
        <label class="check">
          <input v-model="form.enabled" type="checkbox" />
          Fetch new content for this topic
        </label>

        <fieldset class="field">
          <legend>Sources</legend>
          <label v-for="s in sources" :key="s" class="check">
            <input v-model="form.sources" type="checkbox" :value="s" />
            {{ SOURCE_NAMES[s] || s }}
          </label>
        </fieldset>

        <label v-if="form.sources.includes('reddit')" class="field">
          Subreddits <span class="muted small">one per line, without r/</span>
          <textarea v-model="form.subreddits" rows="5"></textarea>
        </label>

        <label v-if="form.sources.includes('feeds')" class="field">
          Feed addresses <span class="muted small">one per line, starting with https://</span>
          <textarea v-model="form.feeds" rows="4"></textarea>
        </label>

        <label v-if="form.sources.includes('inspections')" class="field">
          Inspected businesses
          <span class="muted small">
            Montgomery County, Maryland only. One per line: business name | street address. Only
            inspections that found a problem are summarised, and the name must also match a keyword.
          </span>
          <textarea v-model="form.inspections" rows="3" placeholder="Silver Diner | 12276 Rockville Pike"></textarea>
        </label>

        <label class="field">
          Keywords
          <span class="muted small">
            One per line. Plain phrases match whole words in any case; a line starting with
            <code>re:</code> is a regular expression. Bluesky and GitHub are searched for the plain
            phrases only.
          </span>
          <textarea v-model="form.keywords" rows="8"></textarea>
        </label>

        <div class="prompt-actions">
          <button class="btn btn-primary" :disabled="saving" @click="save">
            {{ selected ? 'Save' : 'Create topic' }}
          </button>
          <span class="muted small">{{ message }}</span>
          <span class="error small">{{ error }}</span>
        </div>
        <p v-if="!selected" class="muted small">
          A new topic starts with no categories. They are added automatically once enough
          summaries come in, and you can edit them here.
        </p>
      </section>

      <section v-if="selected" class="card">
        <h2>Categories</h2>
        <p class="muted small">
          New categories are added automatically from the themes of summaries that fit none of
          these. Adding one also re-checks the summaries in Other and moves those that fit, which
          can take a minute. Edits apply to new summaries; a merge also moves existing ones.
        </p>
        <div class="prompt-actions rebuild">
          <button
            class="btn"
            :class="{ error: asking }"
            :disabled="starting || rebuilding"
            @click="rebuildClick"
          >
            {{ rebuilding || starting ? 'Rebuilding…' : asking ? 'Replace automatic categories?' : 'Rebuild categories' }}
          </button>
          <span v-if="rebuild?.state === 'done'" class="muted small">
            Made {{ rebuild.categories }} categories, kept {{ rebuild.kept }} of yours and re-sorted
            {{ rebuild.summaries }} summaries.
          </span>
          <span v-else-if="rebuild?.state === 'failed'" class="error small">
            Nothing was changed: {{ rebuild.message }}
          </span>
          <span v-else class="muted small">
            Replaces the automatic categories with a new set that follows the Category rule on the
            Prompts tab, and re-sorts the summaries. Categories you added or edited, and summaries
            you moved yourself, stay.
          </span>
        </div>
        <p v-if="catError" class="error small">{{ catError }}</p>

        <p v-if="!active.length" class="muted">
          No categories yet. Summaries are filed under Other until enough come in to propose some.
        </p>
        <ul class="category-list">
          <li v-for="c in active" :key="c.key" class="category">
            <template v-if="editing === c.key">
              <input v-model="draft.name" maxlength="60" />
              <textarea v-model="draft.definition" rows="2" maxlength="500"></textarea>
              <div class="prompt-actions">
                <button class="btn btn-primary" @click="saveEdit(c)">Save</button>
                <button class="btn btn-ghost" @click="editing = null">Cancel</button>
              </div>
            </template>
            <template v-else>
              <div class="category-head">
                <strong>{{ c.name }}</strong>
                <span v-if="isNew(c)" class="pill pill-new">New</span>
                <span class="muted small">
                  {{ c.origin === 'auto' ? `Added automatically ${formatDate(c.created_at)}` : c.origin === 'person' ? 'Added or edited by you' : '' }}
                </span>
              </div>
              <p class="category-def">{{ c.definition }}</p>
              <div class="prompt-actions">
                <button class="btn btn-ghost" @click="startEdit(c)">Edit</button>
                <button class="btn btn-ghost" @click="drop(c)">Drop</button>
                <select v-model="mergeInto[c.key]" aria-label="Merge into">
                  <option :value="undefined">Merge into…</option>
                  <option v-for="o in active.filter((o) => o.key !== c.key)" :key="o.key" :value="o.key">
                    {{ o.name }}
                  </option>
                </select>
                <button class="btn btn-ghost" :disabled="!mergeInto[c.key]" @click="merge(c)">Merge</button>
              </div>
            </template>
          </li>
        </ul>

        <h3 class="add-title">Add a category</h3>
        <div class="add-category">
          <input v-model="adding.name" maxlength="60" placeholder="Name" />
          <textarea v-model="adding.definition" rows="2" maxlength="500" placeholder="What belongs in it"></textarea>
          <div class="prompt-actions">
            <button class="btn" :disabled="!adding.name.trim() || !adding.definition.trim()" @click="add">Add</button>
          </div>
        </div>

        <details v-if="dropped.length" class="dropped">
          <summary class="muted small">Dropped ({{ dropped.length }})</summary>
          <ul class="category-list">
            <li v-for="c in dropped" :key="c.key" class="category">
              <div class="category-head">
                <span>{{ c.name }}</span>
                <button class="btn btn-ghost" @click="restore(c)">Use again</button>
              </div>
            </li>
          </ul>
        </details>
      </section>
  </div>
</template>

<style scoped>
.topic-form { display: flex; flex-direction: column; gap: 12px; }
.field { display: flex; flex-direction: column; gap: 4px; border: none; padding: 0; margin: 0; }
.field legend { padding: 0; margin-bottom: 4px; }
.check { display: flex; align-items: center; gap: 6px; }
.category-list { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 10px; }
.category { border-top: 1px solid var(--border); padding-top: 10px; display: flex; flex-direction: column; gap: 6px; }
.category-head { display: flex; align-items: baseline; gap: 8px; flex-wrap: wrap; }
.category-def { margin: 0; }
.rebuild { margin-bottom: 12px; }
.pill-new { background: var(--accent); color: var(--accent-text); }
.add-title { font-size: 13px; margin-top: 16px; }
.add-category { display: flex; flex-direction: column; gap: 6px; }
.dropped { margin-top: 12px; }
</style>
