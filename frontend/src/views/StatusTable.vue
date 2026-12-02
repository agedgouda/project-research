<script setup>
import { formatDateTime, timeAgo } from '../format.js'

defineProps({ tasks: { type: Array, required: true } })
defineEmits(['clear'])

const LABELS = {
  waiting: 'Not run yet',
  running: 'Running',
  ok: 'OK',
  failed: 'Failed',
  interrupted: 'Stopped without finishing',
  overdue: 'Not running on schedule',
  missed: 'Not read in the last fetch',
  off: 'Off',
}
const CLASSES = {
  running: 'state-running',
  ok: 'state-ok',
  failed: 'state-bad',
  interrupted: 'state-bad',
  overdue: 'state-bad',
  missed: 'state-bad',
}
const clearable = (t) => /^(rebuild|refile|categories):/.test(t.key) && t.state !== 'running'
</script>

<template>
  <div class="table-scroll">
    <table class="data">
      <thead>
        <tr>
          <th>Task</th>
          <th>Status</th>
          <th>Details</th>
          <th>Items</th>
          <th>Last finished</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="t in tasks" :key="t.key">
          <td>
            {{ t.name }}
            <div v-if="t.topics.length" class="muted small">{{ t.topics.join(', ') }}</div>
          </td>
          <td class="state" :class="CLASSES[t.state] || 'muted'">{{ LABELS[t.state] || t.state }}</td>
          <td class="details">{{ t.message || '—' }}</td>
          <td>{{ t.items ?? '—' }}</td>
          <td class="state" :title="t.finished_at ? formatDateTime(t.finished_at) : ''">{{ timeAgo(t.finished_at) }}</td>
          <td><button v-if="clearable(t)" class="btn btn-ghost" @click="$emit('clear', t.key)">Clear</button></td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.table-scroll { overflow-x: auto; }
.state { white-space: nowrap; }
.state-ok { color: var(--green); }
.state-running { color: var(--accent); }
.state-bad { color: var(--red); font-weight: 600; }
.details { overflow-wrap: anywhere; min-width: 180px; }
</style>
