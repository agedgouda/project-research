<script setup>
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { formatDateTime } from '../format.js'
import { checkedAt, clearTask, setFast, status, statusError } from '../status.js'
import StatusTable from './StatusTable.vue'

// Every background task and how it is going, updated while the page is open.
const error = ref('')

onMounted(() => setFast(true))
onBeforeUnmount(() => setFast(false))

const PROBLEMS = ['failed', 'interrupted', 'overdue', 'missed']
const problemsIn = (source) => source.reads.filter((r) => PROBLEMS.includes(r.state)).length
const okIn = (source) => source.reads.filter((r) => r.state === 'ok').length

async function clear(key) {
  error.value = ''
  try {
    await clearTask(key)
  } catch (e) {
    error.value = e.message
  }
}
</script>

<template>
  <div class="page-head">
    <h1 class="page-title">Status</h1>
    <span v-if="checkedAt" class="muted small">Updated {{ checkedAt.toLocaleTimeString() }}</span>
  </div>
  <p v-if="statusError" class="error">{{ statusError }}</p>
  <p v-if="error" class="error">{{ error }}</p>
  <p v-if="!status && !statusError" class="muted">Loading…</p>

  <template v-if="status">
    <section class="card">
      <strong :class="status.problems ? 'error' : 'all-ok'">
        {{ status.problems === 0 ? 'No problems' : status.problems === 1 ? '1 problem' : `${status.problems} problems` }}
      </strong>
      <ul v-if="status.warnings.length" class="warnings">
        <li v-for="w in status.warnings" :key="w" class="error">{{ w }}</li>
      </ul>
    </section>

    <section class="card">
      <h2>Tasks</h2>
      <StatusTable :tasks="status.tasks" @clear="clear" />
    </section>

    <section class="card">
      <h2>Sources</h2>
      <p v-if="!status.sources.length" class="muted">No topic that is on reads a source.</p>
      <details
        v-for="s in status.sources"
        :key="s.source"
        class="source"
        :open="problemsIn(s) > 0 || s.reads.length <= 5"
      >
        <summary>
          <strong>{{ s.name }}</strong>
          <span v-if="s.off" class="muted small">Off: {{ s.off }}</span>
          <span v-else class="small" :class="problemsIn(s) ? 'error' : 'muted'">
            {{ okIn(s) }} of {{ s.reads.length }} read without errors
          </span>
        </summary>
        <StatusTable :tasks="s.reads" />
      </details>
    </section>
    <p class="muted small">Times are when each last finished. Last fetch started {{ formatDateTime(status.tasks[0].started_at) }}.</p>
  </template>
</template>

<style scoped>
.all-ok { color: var(--green); }
.warnings { margin: 8px 0 0; padding-left: 18px; }
.source { border-top: 1px solid var(--border); padding: 8px 0; }
.source summary { cursor: pointer; }
.source summary strong { margin-right: 8px; }
</style>
