<script setup>
import { onBeforeUnmount, ref } from 'vue'
import { api } from '../api.js'

// Deletes a summary on the second click; the first only asks.
const props = defineProps({ id: { type: [String, Number], required: true } })
const emit = defineEmits(['deleted', 'failed'])
const asking = ref(false)
const busy = ref(false)
let timer

async function click() {
  clearTimeout(timer)
  if (!asking.value) {
    asking.value = true
    timer = setTimeout(() => (asking.value = false), 4000)
    return
  }
  busy.value = true
  try {
    await api.deleteSummary(props.id)
    emit('deleted')
  } catch (e) {
    emit('failed', e.message)
  } finally {
    busy.value = false
    asking.value = false
  }
}

onBeforeUnmount(() => clearTimeout(timer))
</script>

<template>
  <button class="btn btn-ghost" :class="{ error: asking }" :disabled="busy" @click.stop="click">
    {{ busy ? 'Deleting…' : asking ? 'Really delete?' : 'Delete' }}
  </button>
</template>
