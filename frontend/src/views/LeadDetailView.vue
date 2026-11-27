<script setup>
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { api } from '../api.js'
import { CATEGORY_LABELS, WORK_TYPE_LABELS, formatDateTime, scoreClass, timeAgo } from '../format.js'

const props = defineProps({ id: { type: String, required: true } })

// The app stores no post text, links or usernames: only this anonymous summary.
const lead = ref(null)
const error = ref('')
const notes = ref('')
const saveState = ref('')
const statusBusy = ref(false)

let saveTimer
let pendingSave = null

async function load() {
  error.value = ''
  try {
    lead.value = await api.getLead(props.id)
    notes.value = lead.value.notes || ''
  } catch (e) {
    error.value = e.message
  }
}

async function saveNotes() {
  saveState.value = 'Saving…'
  pendingSave = api.updateLead(props.id, { notes: notes.value })
  try {
    lead.value = await pendingSave
    saveState.value = 'Saved'
  } catch (e) {
    saveState.value = `Not saved: ${e.message}`
  } finally {
    pendingSave = null
  }
}

function onNotesInput() {
  saveState.value = 'Unsaved changes'
  clearTimeout(saveTimer)
  saveTimer = setTimeout(saveNotes, 600)
}

function flushNotes() {
  if (saveTimer) {
    clearTimeout(saveTimer)
    saveTimer = null
    if (saveState.value === 'Unsaved changes') saveNotes()
  }
}

async function setStatus(status) {
  statusBusy.value = true
  try {
    flushNotes()
    if (pendingSave) await pendingSave
    lead.value = await api.updateLead(props.id, { status })
  } catch (e) {
    error.value = e.message
  } finally {
    statusBusy.value = false
  }
}

onMounted(load)
onBeforeUnmount(flushNotes)
</script>

<template>
  <RouterLink to="/" class="back muted small">← All leads</RouterLink>
  <p v-if="error" class="error">{{ error }}</p>

  <div v-if="lead" class="detail">
    <div class="detail-main">
      <section class="card">
        <div class="post-meta muted small">
          <span>r/{{ lead.subreddit }}</span>
          <span>·</span>
          <span>{{ lead.kind }}</span>
          <span>·</span>
          <span :title="formatDateTime(lead.created_at)">posted {{ timeAgo(lead.created_at) }}</span>
        </div>
        <h2>Summary</h2>
        <p class="lead-summary">{{ lead.summary }}</p>
        <h2>Suggested angle</h2>
        <p class="angle">{{ lead.suggested_angle }}</p>
        <h2>Pain points</h2>
        <ul class="pain-points">
          <li v-for="(p, i) in lead.pain_points" :key="i">{{ p }}</li>
          <li v-if="!lead.pain_points.length" class="muted">None listed</li>
        </ul>
      </section>

      <section class="card">
        <div class="notes-head">
          <h2>Notes</h2>
          <span class="muted small">{{ saveState }}</span>
        </div>
        <textarea
          v-model="notes"
          rows="6"
          placeholder="Your notes. Saves automatically. Please don't paste names or links here."
          @input="onNotesInput"
          @blur="flushNotes"
        ></textarea>
      </section>
    </div>

    <aside class="detail-side">
      <section class="card">
        <div class="status-head">
          <span class="pill" :class="`status-${lead.status}`">{{ lead.status }}</span>
          <span class="score score-lg" :class="scoreClass(lead.fit_score)" title="Fit score">{{ lead.fit_score }}/10</span>
        </div>
        <div class="status-buttons">
          <button class="btn btn-primary" :disabled="statusBusy || lead.status === 'replied'" @click="setStatus('replied')">Replied</button>
          <button class="btn" :disabled="statusBusy || lead.status === 'ignored'" @click="setStatus('ignored')">Ignore</button>
          <button class="btn btn-ghost" :disabled="statusBusy || lead.status === 'new'" @click="setStatus('new')">Reset to New</button>
        </div>
        <dl class="facts">
          <dt>Category</dt>
          <dd>{{ CATEGORY_LABELS[lead.category] || lead.category }}</dd>
          <dt>Current tool</dt>
          <dd>{{ lead.current_tool || '—' }}</dd>
          <dt>Work type</dt>
          <dd>{{ WORK_TYPE_LABELS[lead.work_type] || lead.work_type }}</dd>
          <dt>Team size</dt>
          <dd>{{ lead.team_size || '—' }}</dd>
        </dl>
      </section>
    </aside>
  </div>
</template>
