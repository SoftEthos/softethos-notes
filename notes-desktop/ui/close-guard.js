// A normal window close must wait for queued Enter presses. A failed save
// stays recoverable unless the operator explicitly chooses to leave.
(() => {
  const win = window.__TAURI__?.window?.getCurrentWindow()
  if (!win) return
  let closing = false
  win.onCloseRequested(async event => {
    if (closing) { event.preventDefault(); return }
    closing = true
    try {
      if (window.hasPendingNotes?.()) {
        await window.drainNotes()
        if (window.hasPendingNotes() &&
            !window.confirm('A save failed. Close and discard unsaved changes? Choose Cancel to return to your notes.')) {
          event.preventDefault()
        }
      }
    } catch {
      event.preventDefault()
    } finally {
      closing = false
    }
  }).catch(() => {
    const message = document.createElement('p')
    message.setAttribute('role', 'alert')
    message.textContent = 'Wait for saves to finish before closing this window.'
    document.querySelector('main').prepend(message)
  })
})()
