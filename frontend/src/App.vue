<script setup>
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from './api.js'
import { setSignedIn } from './auth.js'
import { startStatus, status, statusError, stopStatus } from './status.js'

const route = useRoute()
const router = useRouter()
const fetching = ref(false)
const fetchMessage = ref('')

// Only a signed-in page checks how the tasks are going.
watch(
  () => Boolean(route.name) && !route.meta.public,
  (signedIn) => (signedIn ? startStatus() : stopStatus()),
  { immediate: true },
)
const alert = computed(() => {
  if (statusError.value) return 'App not answering'
  const n = status.value?.problems || 0
  return n === 0 ? '' : n === 1 ? '1 problem' : `${n} problems`
})

async function runFetch() {
  fetching.value = true
  fetchMessage.value = ''
  try {
    await api.runFetch()
    fetchMessage.value = 'Fetch started. New summaries will appear in a few minutes.'
  } catch (e) {
    fetchMessage.value = `Could not start fetch: ${e.message}`
  } finally {
    fetching.value = false
  }
}

async function logout() {
  try {
    await api.logout()
  } finally {
    setSignedIn(false)
    router.push('/login')
  }
}
</script>

<template>
  <header v-if="!route.meta.public" class="topbar">
    <div class="topbar-nav">
      <RouterLink to="/" class="brand"><img src="/logo.png" alt="KI Labs" /><span>Research<br />Project</span></RouterLink>
    </div>
    <div class="topbar-actions">
      <RouterLink v-if="alert" to="/status" class="alert" role="alert">{{ alert }}</RouterLink>
      <RouterLink to="/status" class="btn btn-ghost">Status</RouterLink>
      <span v-if="fetchMessage" class="muted small">{{ fetchMessage }}</span>
      <button class="btn" :disabled="fetching" @click="runFetch">
        {{ fetching ? 'Starting…' : 'Fetch now' }}
      </button>
      <button class="btn btn-ghost" @click="logout">Sign out</button>
    </div>
  </header>
  <main>
    <RouterView />
  </main>
</template>
