// Test the callback under the same await/preventDefault contract as Tauri.
import assert from 'node:assert/strict'
let guard, pending = 0, approval = false, release
globalThis.window = {
  __TAURI__: { window: {getCurrentWindow: () => ({
    onCloseRequested: async callback => {guard = callback}
  })}},
  hasPendingNotes: () => pending > 0,
  drainNotes: () => new Promise(resolve => {release = resolve}),
  confirm: () => approval
}
await import('../notes-desktop/ui/close-guard.js')
async function canClose() {
  let allowed = true
  await guard({preventDefault(){allowed = false}})
  return allowed
}
assert.equal(await canClose(), true)
pending=1
const first = canClose()
assert.equal(await canClose(),false)
pending=0
release()
assert.equal(await first,true)
pending=1
const failed = canClose()
release()
assert.equal(await failed, false)
approval=true
const discard = canClose()
release()
assert.equal(await discard,true)
console.log('PASS  Window close waits for saves and confirms failed deliveries')
