<script setup>
import { computed, ref, watch } from 'vue'
import { api } from '../api.js'
import { categoryLabel } from '../format.js'

// Moves a summary to another category. A rebuild leaves it where it is put.
const props = defineProps({
  id: { type: [String, Number], required: true },
  category: { type: String, required: true },
  topic: { type: Object, required: true },
})
const emit = defineEmits(['moved', 'failed'])
const picked = ref(props.category)
const busy = ref(false)

watch(() => [props.id, props.category], () => (picked.value = props.category))

const options = computed(() => props.topic.categories.filter((c) => c.active))
// A dropped category is listed only while the summary is still in it.
const dropped = computed(
  () => props.category !== 'other' && !options.value.some((c) => c.key === props.category),
)

async function move() {
  busy.value = true
  try {
    await api.placeSummary(props.id, picked.value)
    emit('moved', picked.value)
  } catch (e) {
    picked.value = props.category
    emit('failed', e.message)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <select
    v-model="picked"
    class="category-select"
    aria-label="Category"
    :disabled="busy"
    @click.stop
    @change="move"
  >
    <option v-if="dropped" :value="category" disabled>{{ categoryLabel(topic, category) }}</option>
    <option v-for="c in options" :key="c.key" :value="c.key">{{ c.name }}</option>
    <option value="other">Other</option>
  </select>
</template>

<style scoped>
.category-select { max-width: 180px; }
</style>
