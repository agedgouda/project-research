<script setup>
import { computed, onMounted, ref } from 'vue'
import { api } from '../api.js'
import { formatDateTime } from '../format.js'

// The text sent to the AI for each item. Saved edits are used from the next
// fetch on; "Reset to default" goes back to the built-in text.
const props = defineProps({ topic: { type: Object, required: true } })
const prompts = ref([])
const drafts = ref({})
const busy = ref({})
const messages = ref({})
const error = ref('')

function apply(list) {
  prompts.value = list
  drafts.value = Object.fromEntries(list.map((p) => [p.key, p.body]))
}

onMounted(async () => {
  try {
    apply(await api.prompts(props.topic.id))
  } catch (e) {
    error.value = e.message
  }
})

const general = computed(() => prompts.value.filter((p) => !p.key.startsWith('field.')))
const fields = computed(() => prompts.value.filter((p) => p.key.startsWith('field.')))

function changed(p) {
  return drafts.value[p.key].trim() !== p.body
}

async function run(p, action, done) {
  busy.value[p.key] = true
  messages.value[p.key] = ''
  try {
    apply(await action())
    messages.value[p.key] = done
  } catch (e) {
    messages.value[p.key] = `Not saved: ${e.message}`
  } finally {
    busy.value[p.key] = false
  }
}

const save = (p) => run(p, () => api.savePrompt(props.topic.id, p.key, drafts.value[p.key]), 'Saved')
const reset = (p) => run(p, () => api.resetPrompt(props.topic.id, p.key), 'Reset to default')
</script>

<template>
  <p class="muted small">
    The prompts sent to the AI for <strong>{{ topic.name }}</strong>. {topic} becomes the topic's
    name. A saved change is used from the next fetch on; summaries already saved are not changed.
  </p>
  <p v-if="error" class="error">{{ error }}</p>

  <template v-for="group in [
    { title: '', items: general },
    { title: 'Field descriptions', items: fields },
  ]" :key="group.title">
    <h2 v-if="group.title && group.items.length" class="prompt-group">{{ group.title }}</h2>
    <section v-for="p in group.items" :key="p.key" class="card prompt">
      <div class="prompt-head">
        <label :for="`prompt-${p.key}`" class="prompt-label">{{ p.label }}</label>
        <span class="muted small">
          {{ p.is_default ? 'Default' : `Edited ${formatDateTime(p.updated_at)}` }}
        </span>
      </div>
      <p v-if="p.help" class="muted small prompt-help">{{ p.help }}</p>
      <textarea
        :id="`prompt-${p.key}`"
        v-model="drafts[p.key]"
        :rows="p.key === 'instructions' ? 16 : p.key === 'category_rule' ? 6 : 3"
      ></textarea>
      <div class="prompt-actions">
        <button class="btn btn-primary" :disabled="busy[p.key] || !changed(p)" @click="save(p)">
          Save
        </button>
        <button
          class="btn btn-ghost"
          :disabled="busy[p.key] || p.is_default"
          @click="reset(p)"
        >
          Reset to default
        </button>
        <span class="muted small">{{ messages[p.key] }}</span>
      </div>
    </section>
  </template>
</template>
