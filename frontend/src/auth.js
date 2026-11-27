import { api } from './api.js'

// null = not checked yet this page load.
let signedIn = null

export async function isSignedIn() {
  if (signedIn === null) signedIn = await api.me()
  return signedIn
}

export function setSignedIn(value) {
  signedIn = value
}
