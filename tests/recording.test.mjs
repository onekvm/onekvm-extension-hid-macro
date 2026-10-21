import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

let tool
let listener
let textListener
const h = (type, props, children) => ({ type, props, children })
const ref = value => ({ value })
const computed = get => ({ get value() { return get() } })
const vue = { defineComponent: value => value, h, ref, computed, watch: () => {}, onMounted: () => {}, onBeforeUnmount: () => {} }
const naive = Object.fromEntries(['NButton', 'NCheckbox', 'NDropdown', 'NAlert', 'NEmpty', 'NSpin', 'NInput'].map(name => [name, name]))
naive.useDialog = () => ({ warning: () => { throw new Error('unexpected confirmation') } })
const translator = messages => (key, values = {}) =>
  (messages.default[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => String(values[name]))
const window = { OneKVMPluginUI: { v1: {
  vue, naive, i18n: { createTranslator: translator }, icons: { Upload: 'Upload', Ellipsis: 'Ellipsis' },
  toolbox: { Window: 'SharedWindow', register: (_extension, _id, definition) => { tool = definition } },
} } }
runInNewContext(readFileSync(new URL('../web/scripts.js', import.meta.url), 'utf8'), {
  document: { currentScript: { src: 'https://device/api/extension-pages/hid-macro/0.1.4/web/scripts.js' } }, URL,
  window, Uint8Array, DataView, Date, TextDecoder, TextEncoder, btoa, atob,
})
assert.ok(tool)
let imported
let minimized = false
let activity = null
const host = {
  presentation: { value: 'fullscreen' },
  showRecordingStatus: value => { activity = value; minimized = true; return () => { minimized = false; activity = null } },
  subscribeHIDReports: callback => { listener = callback; return () => { listener = null } },
  subscribeKeyboardText: callback => { textListener = callback; return () => { textListener = null } },
  invoke: async (method, payload) => {
    if (method === 'import_script') { imported = payload; return { validation: { valid: true } } }
    if (method === 'list_scripts') return { scripts: [] }
    if (method === 'run_status') return { state: 'idle' }
    throw new Error(`unexpected method ${method}`)
  },
}
const render = tool.component.setup({ host })
function find(node, predicate) {
  if (Array.isArray(node)) return node.map(child => find(child, predicate)).find(Boolean)
  if (!node || typeof node !== 'object') return null
  if (predicate(node)) return node
  const children = node.children && typeof node.children.default === 'function' ? node.children.default() : node.children
  return find(children, predicate) || (Array.isArray(node.props) ? find(node.props, predicate) : null)
}
const record = find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Record')
assert.ok(record)
record.props.onClick()
const start = find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording')
assert.ok(start)
start.props.onClick()
assert.equal(minimized, true)
listener(Uint8Array.of(1, 2, 4, 0, 0, 0, 0, 0), 1000)
listener(Uint8Array.of(1, 0, 0, 0, 0, 0, 0, 0), 1060)
listener(Uint8Array.of(2, 1, 5, 252, 0), 1090)
listener(Uint8Array.of(3, 0, 0xff, 0x7f, 100, 0), 1110)
assert.ok(activity)
assert.deepEqual({ ...activity.stats.value }, { receivedReports: 4, writtenActions: 4 })
assert.equal(find(render(), node => node.type === 'SharedWindow' && node.props.key === 'record').props.open, false)
activity.stop()
assert.equal(listener, null)
assert.equal(minimized, false)
const editor = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.ok(editor)
assert.match(editor.props.source, /HID_KEYBOARD 2 4\nDELAY 60\nHID_KEYBOARD 0\nDELAY 30\nHID_MOUSE 1 5 -4 0\nDELAY 20\nMOUSE_MOVE_ABSOLUTE 0 32767 100/)
await editor.props.save()
assert.match(imported.filename, /^macro-.*\.txt$/)
assert.match(Buffer.from(imported.content, 'base64').toString(), /MOUSE_MOVE_ABSOLUTE 0 32767 100/)

record.props.onClick()
const movement = find(render(), node => node.type === 'NCheckbox')
assert.ok(movement)
movement.props.onUpdateChecked(false)
find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
listener(Uint8Array.of(3, 0, 10, 0, 20, 0), 2000)
listener(Uint8Array.of(3, 0, 30, 0, 40, 0), 2010)
listener(Uint8Array.of(3, 1, 30, 0, 40, 0), 2020)
assert.deepEqual({ ...activity.stats.value }, { receivedReports: 3, writtenActions: 2 })
listener(Uint8Array.of(3, 1, 35, 0, 45, 0), 2030)
listener(Uint8Array.of(3, 0, 35, 0, 45, 0), 2040)
listener(Uint8Array.of(2, 0, 4, 2, 0), 2050)
listener(Uint8Array.of(2, 0, 5, 3, 0), 2060)
listener(Uint8Array.of(2, 1, 0, 0, 0), 2070)
listener(Uint8Array.of(2, 0, 0, 0, 0), 2080)
activity.stop()
const compact = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.ok(compact)
assert.match(compact.props.source, /MOUSE_MOVE_ABSOLUTE 0 30 40\nMOUSE_MOVE_ABSOLUTE 1 30 40/)
assert.match(compact.props.source, /MOUSE_MOVE_ABSOLUTE 1 35 45\nDELAY 10\nMOUSE_MOVE_ABSOLUTE 0 35 45/)
assert.doesNotMatch(compact.props.source, /MOUSE_MOVE_ABSOLUTE 0 10 20/)
assert.match(compact.props.source, /HID_MOUSE 0 4 2 0\nDELAY 10\nHID_MOUSE 0 5 3 0\nDELAY 10\nHID_MOUSE 1 0 0 0/)
record.props.onClick()
find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
assert.equal(typeof textListener, 'function')
textListener('hello\nworld', 3000)
activity.stop()
const typed = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.match(typed.props.source, /STRINGLN hello\nSTRING world/)
assert.equal(textListener, null)
assert.equal(activity, null)
assert.equal(minimized, false)
host.presentation.value = 'window'
record.props.onClick()
find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
assert.equal(minimized, true, 'desktop recording also uses the console status bar')
activity.stop()
assert.equal(activity, null)
console.log('HID recording: shared status, counters, stop/restore, full path and compact click-position replay passed')
