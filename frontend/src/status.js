import { ref } from 'vue'
import { api } from './api.js'

// How every task is going, shared by the header and the Status page.
export const status = ref(null)
// Why the status could not be read, if it could not.
export const statusError = ref('')
export const checkedAt = ref(null)

const SLOW_MS = 30000
const FAST_MS = 4000
const TIMEOUT_MS = 20000

let timer
let running = false
let fast = false
let checking = false

async function check() {
  clearTimeout(timer)
  if (!running || checking) return
  checking = true
  let timeout
  try {
    if (!document.hidden) {
      const late = new Promise((_, reject) => {
        timeout = setTimeout(() => reject(new Error('no answer')), TIMEOUT_MS)
      })
      status.value = await Promise.race([api.status(), late])
      statusError.value = ''
      checkedAt.value = new Date()
    }
  } catch (e) {
    statusError.value = `The app is not answering: ${e.message}`
  } finally {
    clearTimeout(timeout)
    checking = false
    if (running) timer = setTimeout(check, fast ? FAST_MS : SLOW_MS)
  }
}

document.addEventListener('visibilitychange', () => {
  if (!document.hidden) check()
})

export function startStatus() {
  if (running) return
  running = true
  check()
}

export function stopStatus() {
  running = false
  clearTimeout(timer)
  status.value = null
  statusError.value = ''
}

// Every few seconds while the Status page is open.
export function setFast(value) {
  fast = value
  if (value) check()
}

export async function clearTask(key) {
  status.value = await api.dismissStatus(key)
}
