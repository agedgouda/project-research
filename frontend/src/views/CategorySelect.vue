<script setup>
import { computed, ref } from 'vue'
import { api } from '../api.js'
import { categoryLabel } from '../format.js'

// Shows a summary's categories and lets a person change them. A rebuild
// leaves it where it is put. The first one is the main category.
const props = defineProps({
  id: { type: [String, Number], required: true },
  categories: { type: Array, required: true },
  topic: { type: Object, required: true },
})
const emit = defineEmits(['moved', 'failed'])

const dialog = ref(null)
const busy = ref(false)
const draft = ref([])

// Categories in use, then dropped ones the summary is still in.
const options = computed(() => {
  const used = props.topic.categories.filter((c) => c.active)
  const gone = props.categories
    .filter((key) => key !== 'other' && !used.some((c) => c.key === key))
    .map((key) => ({ key, name: `${categoryLabel(props.topic, key)} (dropped)` }))
  return [...used, ...gone]
})

function open() {
  draft.value = props.categories.filter((key) => key !== 'other')
  dialog.value.showModal()
}

async function save() {
  busy.value = true
  try {
    const saved = await api.placeSummary(props.id, draft.value)
    dialog.value.close()
    emit('moved', saved.categories)
  } catch (e) {
    dialog.value.close()
    emit('failed', e.message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="category-select" @click.stop>
    <button class="btn btn-ghost current" title="Change categories" @click="open">
      <span v-for="key in categories" :key="key" class="pill">{{ categoryLabel(topic, key) }}</span>
      <span aria-hidden="true">▾</span>
    </button>
    <dialog ref="dialog" class="menu" aria-label="Categories">
      <label v-for="c in options" :key="c.key" class="option">
        <input v-model="draft" type="checkbox" :value="c.key" />
        <span>{{ c.name }}</span>
        <span v-if="draft[0] === c.key" class="muted small">main</span>
      </label>
      <p class="muted small">The first one ticked is the main category. None ticked means Other.</p>
      <div class="menu-actions">
        <button class="btn btn-primary" :disabled="busy" @click="save">Save</button>
        <button class="btn btn-ghost" :disabled="busy" @click="dialog.close()">Cancel</button>
      </div>
    </dialog>
  </div>
</template>

<style scoped>
.category-select { display: inline-block; }
.current { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; text-align: left; white-space: normal; max-width: 220px; }
.menu {
  width: 320px; max-width: 90vw; padding: 14px 16px; white-space: normal;
  background: var(--card); color: var(--text); border: 1px solid var(--border); border-radius: 6px;
}
.menu::backdrop { background: rgb(0 0 0 / 30%); }
.option { display: flex; align-items: baseline; gap: 6px; padding: 3px 0; }
.menu p { margin: 6px 0; }
.menu-actions { display: flex; gap: 6px; }
</style>
