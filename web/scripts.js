(() => {
  const runtime = window.OneKVMPluginUI.v1
  const { vue, naive, i18n, toolbox, icons } = runtime
  const inToolbox = new URL(document.currentScript.src).pathname.endsWith('/scripts.js')
  const { defineComponent, h, ref, computed, onMounted, onBeforeUnmount } = vue
  const { NButton, NCheckbox, NDropdown, NAlert, NEmpty, NSpin, NInput, NModal, useDialog } = naive
  const tr = i18n.createTranslator({
    default: { import: 'Import .txt', empty: 'Import a BadUSB .txt script to get started.', run: 'Run', stop: 'Stop', continue: 'Continue', download: 'Download original', delete: 'Delete', actions: 'Script actions', retry: 'Retry', replaceTitle: 'Replace script?', replace: 'Replace', cancel: 'Cancel', replaceText: 'A script named {filename} already exists. Replace it? A running snapshot continues unchanged.', deleteTitle: 'Delete script?', deleteText: 'Delete {filename}?', line: 'Line {current} / {total}', running: 'Running', 'waiting-for-user': 'Waiting for you', completed: 'Completed', cancelled: 'Cancelled', failed: 'Failed', idle: 'Ready', importing: 'Importing scripts…', tooLarge: '{filename}: maximum size is 256 KiB.', invalidName: '{filename}: choose a .txt file.', taskContinues: 'Closing this window keeps the macro running.', invalid: 'Imported, but validation failed: {error}' },
    zh: { import: '导入 .txt', empty: '导入 BadUSB .txt 脚本即可开始。', run: '执行', stop: '停止', continue: '继续', download: '下载原文件', delete: '删除', actions: '脚本操作', retry: '重试', replaceTitle: '替换脚本？', replace: '替换', cancel: '取消', replaceText: '已存在 {filename}，是否替换？正在运行的快照不受影响。', deleteTitle: '删除脚本？', deleteText: '删除 {filename}？', line: '第 {current} / {total} 行', running: '执行中', 'waiting-for-user': '等待继续', completed: '已完成', cancelled: '已取消', failed: '执行失败', idle: '就绪', importing: '正在导入脚本…', tooLarge: '{filename}：文件不能超过 256 KiB。', invalidName: '{filename}：请选择 .txt 文件。', taskContinues: '关闭窗口后，宏任务仍会继续。', invalid: '已导入，但校验失败：{error}' },
    'zh-TW': { import: '匯入 .txt', empty: '匯入 BadUSB .txt 指令碼即可開始。', run: '執行', stop: '停止', continue: '繼續', download: '下載原始檔案', delete: '刪除', actions: '指令碼操作', retry: '重試', replaceTitle: '取代指令碼？', replace: '取代', cancel: '取消', replaceText: '已存在 {filename}，是否取代？正在執行的快照不受影響。', deleteTitle: '刪除指令碼？', deleteText: '刪除 {filename}？', line: '第 {current} / {total} 行', running: '執行中', 'waiting-for-user': '等待繼續', completed: '已完成', cancelled: '已取消', failed: '執行失敗', idle: '就緒', importing: '正在匯入指令碼…', tooLarge: '{filename}：檔案不能超過 256 KiB。', invalidName: '{filename}：請選擇 .txt 檔案。', taskContinues: '關閉視窗後，巨集工作仍會繼續。', invalid: '已匯入，但驗證失敗：{error}' },
  })
  const editorText = i18n.createTranslator({
    default: { create: 'New script', record: 'Record', startRecording: 'Start recording', recordTitle: 'Record HID macro', recordHeading: 'Record keyboard and mouse input', recordIntro: 'Use the console after starting. Stop to edit and save your script.', keepMovement: 'Record mouse movement path', movementHint: 'Keep the full movement path for playback.', compactHint: 'Skip idle movement; keep positioning for clicks, dragging and scrolling.', pageHint: 'Keep this page open while recording.', textHint: 'Text sent with “Send text” is also recorded.', recording: 'Recording', finish: 'Stop recording', recordingHint: 'Typed passwords are also stored in the script.', edit: 'Edit', filename: 'Filename', source: 'Script', language: 'Uses Flipper BadUSB syntax', save: 'Save script', cancel: 'Cancel', nameRequired: 'Enter a .txt filename.', sourceRequired: 'Enter script content.', tooLarge: 'Script exceeds 256 KiB.', recordUnavailable: 'Input recording requires an updated OneKVM UI.', recordUnsupported: 'This HID report cannot be recorded.', recordInterrupted: 'Recording stopped because a macro took control of HID.', changed: 'This script changed while you were editing. Reload it before saving.' },
    zh: { create: '新建脚本', record: '录制', startRecording: '开始录制', recordTitle: '录制 HID 宏', recordHeading: '录制键盘和鼠标操作', recordIntro: '开始后在控制台操作，停止后可编辑并保存脚本。', keepMovement: '记录鼠标移动轨迹', movementHint: '保留完整移动路径，回放时还原鼠标轨迹。', compactHint: '省略空闲移动，保留点击、拖拽和滚轮所需的定位。', pageHint: '录制时请保持此页面打开。', textHint: '“发送文字”的内容也会被记录。', recording: '录制中', finish: '停止录制', recordingHint: '输入的密码也会写入脚本。', edit: '编辑', filename: '文件名', source: '脚本', language: '采用 Flipper BadUSB 语法', save: '保存脚本', cancel: '取消', nameRequired: '请输入 .txt 文件名。', sourceRequired: '请输入脚本内容。', tooLarge: '脚本不能超过 256 KiB。', recordUnavailable: '录制输入需要更新 OneKVM 界面。', recordUnsupported: '该 HID 报告无法录制。', recordInterrupted: '宏接管了 HID，录制已停止。', changed: '编辑期间脚本已改变，请重新载入后保存。' },
    'zh-TW': { create: '新增指令碼', record: '錄製', startRecording: '開始錄製', recordTitle: '錄製 HID 巨集', recordHeading: '錄製鍵盤和滑鼠操作', recordIntro: '開始後在控制台操作，停止後可編輯並儲存指令碼。', keepMovement: '記錄滑鼠移動軌跡', movementHint: '保留完整移動路徑，重播時還原滑鼠軌跡。', compactHint: '省略閒置移動，保留點擊、拖曳和滾輪所需的定位。', pageHint: '錄製時請保持此頁面開啟。', textHint: '「傳送文字」的內容也會被記錄。', recording: '錄製中', finish: '停止錄製', recordingHint: '輸入的密碼也會寫入指令碼。', edit: '編輯', filename: '檔案名稱', source: '指令碼', language: '採用 Flipper BadUSB 語法', save: '儲存指令碼', cancel: '取消', nameRequired: '請輸入 .txt 檔名。', sourceRequired: '請輸入指令碼內容。', tooLarge: '指令碼不能超過 256 KiB。', recordUnavailable: '錄製輸入需要更新 OneKVM 介面。', recordUnsupported: '此 HID 報告無法錄製。', recordInterrupted: '巨集接管了 HID，錄製已停止。', changed: '編輯期間指令碼已變更，請重新載入後儲存。' },
  })
  function encode(bytes) {
    let binary = ''
    for (let i = 0; i < bytes.length; i += 8192) binary += String.fromCharCode(...bytes.subarray(i, i + 8192))
    return btoa(binary)
  }
  function reportCommand(report) {
    if (report[0] === 1 && report.length === 8) {
      const keys = [...report.subarray(2)].filter(Boolean)
      if (keys.some(key => key > 0x75)) throw new Error(editorText('recordUnsupported'))
      return `HID_KEYBOARD ${report[1]}${keys.length ? ` ${keys.join(' ')}` : ''}`
    }
    if (report[0] === 2 && report.length === 5) {
      const signed = byte => byte > 127 ? byte - 256 : byte
      return `HID_MOUSE ${report[1]} ${signed(report[2])} ${signed(report[3])} ${signed(report[4])}`
    }
    if (report[0] === 3 && report.length === 6) {
      const view = new DataView(report.buffer, report.byteOffset, report.byteLength)
      return `MOUSE_MOVE_ABSOLUTE ${report[1]} ${view.getUint16(2, true)} ${view.getUint16(4, true)}`
    }
    return ''
  }
  function stringCommands(text) {
    const lines = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n')
    const commands = []
    for (let index = 0; index < lines.length; index++) {
      const last = index === lines.length - 1
      if (last && lines[index] === '') break
      const verb = last ? 'STRING' : 'STRINGLN'
      commands.push(lines[index] ? `${verb} ${lines[index]}` : verb)
    }
    return commands
  }
  // Convert whole recordings so an unsupported chord can keep its exact raw
  // states without mixing raw reports with partially held BadUSB keys.
  function badusbRecording(lines, mapping) {
    const names = new Map([
      [0x28, 'ENTER'], [0x29, 'ESC'], [0x2a, 'BACKSPACE'], [0x2b, 'TAB'],
      [0x2c, 'SPACE'], [0x39, 'CAPSLOCK'], [0x46, 'PRINTSCREEN'],
      [0x47, 'SCROLLLOCK'], [0x48, 'PAUSE'], [0x49, 'INSERT'],
      [0x4a, 'HOME'], [0x4b, 'PAGEUP'], [0x4c, 'DELETE'], [0x4d, 'END'],
      [0x4e, 'PAGEDOWN'], [0x4f, 'RIGHT'], [0x50, 'LEFT'],
      [0x51, 'DOWN'], [0x52, 'UP'], [0x53, 'NUMLOCK'], [0x65, 'MENU'],
    ])
    for (let f = 1; f <= 24; f++) names.set(f <= 12 ? 0x39 + f : 0x5b + f, `F${f}`)
    for (const [character, reports] of Object.entries(mapping || {})) {
      const normal = reports.normal
      if (normal?.length && normal[0].modifiers === 0 && normal[0].keys?.length === 1 &&
          normal.slice(1).every(report => report.modifiers === 0 && report.keys?.every(key => key === 0))) {
        if (!names.has(normal[0].keys[0])) names.set(normal[0].keys[0], character)
      }
    }
    const modifiers = ['CTRL', 'SHIFT', 'ALT', 'GUI']
    const buttons = ['LEFTCLICK', 'RIGHTCLICK', 'MIDDLECLICK']
    let keyboard = []
    let mouse = []
    const converted = []
    const update = (previous, next) => {
      converted.push(...previous.filter(key => !next.includes(key)).reverse().map(key => `RELEASE ${key}`))
      converted.push(...next.filter(key => !previous.includes(key)).map(key => `HOLD ${key}`))
    }
    for (const line of lines) {
      const [verb, ...values] = line.split(' ')
      if (verb === 'HID_KEYBOARD') {
        const [bits, ...keys] = values.map(Number)
        if (bits & 0xf0 || keys.some(key => !names.has(key))) return lines
        const next = [...modifiers.filter((_, bit) => bits & 1 << bit), ...keys.map(key => names.get(key))]
        if (next.length + mouse.length > 5) return lines
        update(keyboard, next)
        keyboard = next
      } else if (verb === 'HID_MOUSE') {
        const [bits, x, y, wheel] = values.map(Number)
        if (bits & ~7) return lines
        const next = buttons.filter((_, bit) => bits & 1 << bit)
        if (next.length + keyboard.length > 5) return lines
        update(mouse, next)
        mouse = next
        if (x || y) converted.push(`MOUSE_MOVE ${x} ${y}`)
        if (wheel) converted.push(`MOUSE_SCROLL ${wheel}`)
      } else converted.push(line)
    }
    return converted
  }
  const BADUSB_SYNTAX_URL = 'https://github.com/flipperdevices/flipperzero-firmware/blob/7f0b6e1c14431708cfde75ae1ba13df59e868041/documentation/file_formats/BadUsbScriptFormat.md'
  const MacroEditor = defineComponent({
    props: ['filename', 'source', 'lockedName', 'saving', 'hint', 'save', 'cancel', 'setFilename', 'setSource'],
    setup(props) {
      const gutterRef = ref(null)
      function syncGutter(event) {
        if (gutterRef.value) gutterRef.value.scrollTop = event.target.scrollTop
      }
      return () => {
        const lineCount = Math.max(1, String(props.source || '').split('\n').length)
        const numbers = Array.from({ length: lineCount }, (_, index) => String(index + 1)).join('\n')
        return h('section', { class: 'hid-macro-editor', onKeydown: event => {
          if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); props.cancel() }
        } }, [
        props.hint ? h('p', { class: 'hid-macro-hint' }, props.hint) : null,
        h('label', { class: 'hid-macro-field' }, [h('span', editorText('filename')), h(NInput, { value: props.filename, placeholder: 'macro.txt', disabled: props.saving, maxlength: 255, onUpdateValue: props.setFilename })]),
        h('div', { class: 'hid-macro-field hid-macro-field--source' }, [
          h('div', { class: 'hid-macro-field-head' }, [
            h('span', editorText('source')),
            h('a', {
              class: 'hid-macro-syntax',
              href: BADUSB_SYNTAX_URL,
              target: '_blank',
              rel: 'noopener noreferrer',
            }, [
              h(icons.ExternalLink, { size: 14, 'aria-hidden': 'true' }),
              editorText('language'),
            ]),
          ]),
          h('div', { class: 'hid-macro-code' }, [
            h('pre', { ref: gutterRef, class: 'hid-macro-gutter', 'aria-hidden': 'true' }, numbers),
            h('textarea', {
              class: 'hid-macro-code-input',
              value: props.source,
              placeholder: 'REM ...\nSTRING hello',
              spellcheck: 'false',
              wrap: 'off',
              disabled: props.saving,
              onInput: event => props.setSource(event.target.value),
              onScroll: syncGutter,
            }),
          ]),
        ]),
        h('div', { class: 'hid-macro-editor-actions' }, [
          h(NButton, { disabled: props.saving, onClick: props.cancel }, { default: () => editorText('cancel') }),
          h(NButton, { type: 'primary', loading: props.saving, onClick: props.save }, { default: () => editorText('save') }),
        ]),
      ])
      }
    },
  })
  const ScriptRow = defineComponent({
    props: ['script', 'busy', 'run', 'actions', 'active'],
    setup(props) {
      return () => h('li', { class: 'hid-macro-row' }, [
        h('span', { class: 'hid-macro-filename', title: props.script.filename }, props.script.filename),
        h(NButton, { size: 'small', disabled: props.busy, onClick: () => props.run(props.script) }, { default: () => tr('run') }),
        h(NDropdown, { trigger: 'click', options: [{ key: 'edit', label: editorText('edit') }, { key: 'download', label: tr('download') }, { key: 'delete', label: tr('delete') }], onSelect: action => props.actions(props.script, action) }, {
          default: () => h(NButton, { quaternary: true, size: 'small', 'aria-label': `${tr('actions')}: ${props.script.filename}` }, { icon: () => h(icons.Ellipsis, { size: 16 }) }),
        }),
      ])
    },
  })
  // The settings host has no console window owner or HID report subscriptions.
  const SettingsWindow = defineComponent({
    inheritAttrs: false,
    props: ['open', 'title', 'width', 'height'],
    emits: ['close'],
    setup(props, { slots, emit }) {
      return () => h(NModal, {
        show: props.open, preset: 'card', title: props.title,
        class: 'hid-macro-settings-window',
        style: { width: `min(calc(100vw - 32px), ${props.width || 440}px)` },
        'onUpdate:show': show => { if (!show) emit('close') },
      }, { default: () => h('div', {
        style: { display: 'flex', flexDirection: 'column', height: `min(calc(100dvh - 180px), ${(props.height || 430) - 90}px)` },
      }, slots.default?.()) })
    },
  })
  const MiniWindow = inToolbox ? toolbox.Window : SettingsWindow
  const pageText = i18n.createTranslator({
    default: { recording: 'Record in console', hint: 'Manage and replay scripts here. To record keyboard and mouse actions, open HID Macros in the console toolbox.' },
    zh: { recording: '前往控制台录制', hint: '在此管理和回放宏脚本。录制键鼠操作，请使用控制台工具箱中的 HID 宏。' },
    'zh-TW': { recording: '前往控制台錄製', hint: '在此管理和重播巨集指令碼。錄製鍵鼠操作，請使用控制台工具箱中的 HID 巨集。' },
  })
  const TaskStatus = defineComponent({
    props: ['status', 'busy', 'pending', 'stop', 'resume'],
    setup(props) {
      return () => {
        const waiting = props.status.state === 'waiting-for-user'
        if (!waiting && !props.status.error) return null
        return h('footer', { class: 'hid-macro-status', 'aria-live': 'polite' }, [
          props.status.error ? h(NAlert, { type: 'error', showIcon: false }, { default: () => props.status.error }) : null,
          waiting ? h(NButton, { type: 'primary', loading: props.pending, onClick: props.resume }, { default: () => tr('continue') }) : null,
        ])
      }
    },
  })
  const definition = {
    apiVersion: 1,
    styles: [`
      .hid-macro { display:flex; flex-direction:column; gap:12px; }
      .hid-macro-head { display:flex; justify-content:flex-end; flex-wrap:wrap; gap:8px; }
      .hid-macro-list { list-style:none; margin:0; padding:0; }
      .hid-macro-row { display:flex; align-items:center; gap:8px; min-height:48px; border-bottom:1px solid var(--border); }
      .hid-macro-filename { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
      .hid-macro-status { display:flex; flex-wrap:wrap; align-items:center; gap:8px; border-top:1px solid var(--border); padding-top:12px; }
      .hid-macro-progress { display:flex; flex-direction:column; flex:1; min-width:180px; gap:4px; }
      .hid-macro-progress strong { font-weight:600; }
      .hid-macro-progress small, .hid-macro-hint { color:var(--onekvm-text-tertiary); }
      .extension-tool-view:has(.hid-macro-editor), .hid-macro:has(.hid-macro-editor) { height:100%; min-height:0; }
      .extension-child-window .tool-window-content:has(.hid-macro-editor) { display:flex; flex-direction:column; }
      .hid-macro-editor { display:flex; flex:1; flex-direction:column; gap:12px; min-width:0; min-height:0; }
      .hid-macro-hint { margin:0; line-height:1.5; }
      .hid-macro-field { display:flex; flex-direction:column; gap:5px; min-width:0; font-size:13px; font-weight:600; }
      .hid-macro-field-head { display:flex; align-items:baseline; justify-content:space-between; gap:8px; }
      .hid-macro-syntax { display:inline-flex; align-items:center; gap:4px; flex:none; font-size:12px; font-weight:400; color:var(--onekvm-text-tertiary); text-decoration:none; }
      .hid-macro-syntax:hover { color:var(--primary); }
      .hid-macro-field--source { flex:1; min-height:0; }
      .hid-macro-code { display:flex; flex:1; min-height:0; overflow:hidden; border:1px solid var(--border); border-radius:6px; background:var(--onekvm-surface-overlay, transparent); }
      .hid-macro-gutter, .hid-macro-code-input { box-sizing:border-box; margin:0; padding:8px 0; border:0; font:13px/20px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; white-space:pre; }
      .hid-macro-gutter { flex:none; min-width:2.5em; padding-right:8px; padding-left:8px; overflow:hidden; text-align:right; color:var(--onekvm-text-tertiary); user-select:none; }
      .hid-macro-code-input { flex:1; min-width:0; height:100%; padding-right:8px; padding-left:8px; resize:none; outline:none; overflow:auto; color:inherit; background:transparent; }
      .hid-macro-field .n-input { font-weight:400; }
      .hid-macro-editor-actions { display:flex; justify-content:flex-end; gap:8px; }
      .hid-macro-record-setup { display:flex; flex-direction:column; gap:20px; min-height:100%; font-size:13px; }
      .hid-macro-record-setup p { margin:0; line-height:1.5; }
      .hid-macro-record-intro { display:flex; align-items:flex-start; gap:12px; }
      .hid-macro-record-symbol { display:flex; flex:none; align-items:center; justify-content:center; width:40px; height:40px; border-radius:8px; color:var(--primary); background:var(--onekvm-surface-raised); }
      .hid-macro-record-intro h3 { margin:0 0 4px; font-size:15px; font-weight:600; line-height:1.5; }
      .hid-macro-record-intro p { color:var(--onekvm-text-secondary); }
      .hid-macro-record-option { display:flex; flex-direction:column; gap:4px; }
      .hid-macro-record-option p { padding-left:26px; color:var(--onekvm-text-tertiary); font-size:12px; }
      .hid-macro-record-notes { display:flex; flex-direction:column; gap:4px; color:var(--onekvm-text-tertiary); font-size:12px; }
      .hid-macro-record-notes p { display:flex; align-items:flex-start; gap:8px; }
      .hid-macro-record-notes svg { flex:none; margin-top:2px; }
      .hid-macro-record-setup .hid-macro-editor-actions { margin-top:auto; padding-top:4px; }
    `],
    component: defineComponent({
      props: { host: { type: Object, required: true } },
      setup({ host }) {
        const dialog = useDialog()
        const scripts = ref([])
        const status = ref({ state: 'idle' })
        const loading = ref(true)
        const importing = ref(false)
        const pending = ref(false)
        const error = ref('')
        const input = ref(null)
        const editorOpen = ref(false)
        const editorScript = ref(null)
        const draftName = ref('')
        const draftSource = ref('')
        const saving = ref(false)
        const recordOpen = ref(false)
        const keepMovement = ref(true)
        const recording = ref(false)
        const startingRecording = ref(false)
        const recordCount = ref(0)
        const recordedCommandCount = ref(0)
        const busy = computed(() => ['running', 'waiting-for-user'].includes(status.value.state))
        let alive = true
        let timer = 0
        let generation = 0
        let pollPending = false
        let actionEpoch = 0
        let unsubscribeReports = null
        let unsubscribeText = null
        let restoreRecordingTool = null
        let recordedLines = []
        let recordedLength = 0
        let lastReportAt = null
        let lastMouseButtons = 0
        let pendingRelative = []
        let pendingAbsolute = null
        let recordingMapping = {}
        const confirmations = new Set()
        const describe = value => value instanceof Error ? value.message : String(value)
        async function refresh() {
          const current = ++generation
          const epoch = actionEpoch
          loading.value = true
          error.value = ''
          const results = await Promise.allSettled([host.invoke('list_scripts'), host.invoke('run_status')])
          if (!alive || current !== generation) return
          if (results[0].status === 'fulfilled') scripts.value = results[0].value.scripts
          if (results[1].status === 'fulfilled' && epoch === actionEpoch) status.value = results[1].value
          const failure = results.find(result => result.status === 'rejected')
          if (failure) error.value = describe(failure.reason)
          loading.value = false
        }
        async function poll() {
          if (!alive || pollPending) return
          pollPending = true
          const epoch = actionEpoch
          try {
            const next = await host.invoke('run_status')
            if (alive && epoch === actionEpoch) {
              status.value = next
              if (recording.value && ['running', 'waiting-for-user'].includes(next.state)) {
                stopRecording()
                error.value = editorText('recordInterrupted')
              }
            }
          }
          catch (failure) { if (alive) error.value = describe(failure) }
          finally { pollPending = false; if (alive) timer = window.setTimeout(poll, busy.value ? 400 : 1500) }
        }
        async function action(method, payload) {
          if (pending.value) return
          actionEpoch++
          pending.value = true
          error.value = ''
          try { const next = await host.invoke(method, payload); if (alive) status.value = next }
          catch (failure) { if (alive) error.value = describe(failure) }
          finally { if (alive) pending.value = false }
        }
        function confirm(title, text, positive, action) {
          return new Promise(resolve => {
            const finish = value => { confirmations.delete(cancel); resolve(value) }
            const prompt = dialog.warning({ title, content: text, positiveText: positive, negativeText: tr('cancel'),
              onPositiveClick: async () => {
                try {
                  if (action) await action()
                  finish(true)
                  return true
                } catch (failure) {
                  if (alive) error.value = describe(failure)
                  return false
                }
              }, onNegativeClick: () => finish(false), onClose: () => finish(false), onMaskClick: () => finish(false), onEsc: () => finish(false) })
            const cancel = () => { finish(false); prompt.destroy() }
            confirmations.add(cancel)
          })
        }
        function newFilename() {
          return `macro-${new Date().toISOString().replace(/[:.]/g, '-')}.txt`
        }
        function beginNew() {
          error.value = ''
          editorScript.value = null
          draftName.value = newFilename()
          draftSource.value = ''
          editorOpen.value = true
        }
        async function beginEdit(script) {
          error.value = ''
          try {
            const file = await host.invoke('download_script', { id: script.id })
            if (!alive) return
            editorScript.value = script
            draftName.value = file.filename
            draftSource.value = new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(atob(file.content), c => c.charCodeAt(0)))
            editorOpen.value = true
          } catch (failure) { if (alive) error.value = describe(failure) }
        }
        function stopRecording() {
          if (!recording.value) return
          unsubscribeReports?.()
          unsubscribeReports = null
          unsubscribeText?.()
          unsubscribeText = null
          recording.value = false
          restoreRecordingTool?.()
          restoreRecordingTool = null
          if (alive) {
            editorScript.value = null
            draftName.value = newFilename()
            draftSource.value = `${badusbRecording(recordedLines, recordingMapping).join('\n')}\n`
            recordOpen.value = false
            editorOpen.value = true
          }
        }
        function appendRecorded(commands, timestamp) {
          if (!commands.length) return
          const elapsed = lastReportAt == null ? 0 : Math.max(0, Math.round(timestamp - lastReportAt))
          const next = [...(elapsed ? [`DELAY ${Math.min(elapsed, 2147483647)}`] : []), ...commands]
          const addition = next.reduce((length, line) => length + line.length + 1, 0)
          if (recordedLength + addition + 1 > 262144) throw new Error(editorText('tooLarge'))
          recordedLines.push(...next)
          recordedLength += addition
          lastReportAt = timestamp
        }
        function compactMouse(report, timestamp) {
          const buttons = report[1]
          const commands = []
          if (report[0] === 3) {
            commands.push(...pendingRelative)
            pendingRelative = []
            const view = new DataView(report.buffer, report.byteOffset, report.byteLength)
            const x = view.getUint16(2, true)
            const y = view.getUint16(4, true)
            if (buttons === 0 && lastMouseButtons === 0) { pendingAbsolute = { x, y }; return commands }
            if (lastMouseButtons === 0) commands.push({ command: `MOUSE_MOVE_ABSOLUTE 0 ${x} ${y}`, timestamp })
            commands.push({ command: `MOUSE_MOVE_ABSOLUTE ${buttons} ${x} ${y}`, timestamp })
            pendingAbsolute = null
          } else {
            const signed = byte => byte > 127 ? byte - 256 : byte
            const x = signed(report[2])
            const y = signed(report[3])
            const wheel = signed(report[4])
            if (pendingAbsolute) {
              commands.push({ command: `MOUSE_MOVE_ABSOLUTE 0 ${pendingAbsolute.x} ${pendingAbsolute.y}`, timestamp })
              pendingAbsolute = null
            }
            if (buttons === 0 && lastMouseButtons === 0 && wheel === 0 && (x || y)) {
              pendingRelative.push({ command: reportCommand(report), timestamp })
              if (pendingRelative.length > 6000) throw new Error(editorText('tooLarge'))
              return commands
            }
            commands.push(...pendingRelative)
            pendingRelative = []
            if (buttons !== lastMouseButtons || wheel || x || y) commands.push({ command: reportCommand(report), timestamp })
          }
          lastMouseButtons = buttons
          return commands
        }
        function beginRecordingSetup() {
          error.value = ''
          recordOpen.value = true
        }
        async function startRecording() {
          if (busy.value || recording.value || startingRecording.value) return
          if (typeof host.subscribeHIDReports !== 'function' || typeof host.showRecordingStatus !== 'function' || !MiniWindow) { error.value = editorText('recordUnavailable'); return }
          startingRecording.value = true
          try {
            const snapshot = await host.invoke('recording_layout')
            if (!alive || !recordOpen.value || busy.value) return
            recordingMapping = snapshot.mapping || {}
          } catch (failure) {
            if (alive) error.value = describe(failure)
            return
          } finally { startingRecording.value = false }
          recordedLines = ['REM Recorded by OneKVM HID Macros']
          recordedLength = recordedLines[0].length
          lastReportAt = null
          lastMouseButtons = 0
          pendingRelative = []
          pendingAbsolute = null
          recordCount.value = 0
          recordedCommandCount.value = 0
          try {
            const recordCommands = (commands, timestamp, countReport) => {
              for (const item of commands) if (item.command) {
                appendRecorded([item.command], item.timestamp)
                recordedCommandCount.value++
              }
              if (countReport) recordCount.value++
            }
            unsubscribeReports = host.subscribeHIDReports((report, timestamp) => {
              if (!alive || !recording.value) return
              try {
                const compact = !keepMovement.value && (report[0] === 2 || report[0] === 3)
                const commands = compact ? compactMouse(report, timestamp)
                  : [...pendingRelative, { command: reportCommand(report), timestamp }]
                if (!compact) pendingRelative = []
                recordCommands(commands, timestamp, true)
              } catch (failure) {
                stopRecording()
                error.value = describe(failure)
              }
            })
            unsubscribeText = typeof host.subscribeKeyboardText === 'function'
              ? host.subscribeKeyboardText((text, timestamp) => {
                if (!alive || !recording.value || !text) return
                try { recordCommands(stringCommands(text).map(command => ({ command, timestamp })), timestamp, true) }
                catch (failure) {
                  stopRecording()
                  error.value = describe(failure)
                }
              })
              : null
            recording.value = true
            recordOpen.value = false
            restoreRecordingTool = host.showRecordingStatus({
              stats: computed(() => ({ receivedReports: recordCount.value, writtenActions: recordedCommandCount.value })),
              stop: stopRecording,
            })
          } catch (failure) {
            unsubscribeReports?.()
            unsubscribeReports = null
            unsubscribeText?.()
            unsubscribeText = null
            recording.value = false
            recordOpen.value = true
            error.value = describe(failure)
          }
        }
        async function saveDraft() {
          if (saving.value) return
          const name = draftName.value.trim()
          if (!name || !name.toLowerCase().endsWith('.txt')) { error.value = editorText('nameRequired'); return }
          if (!draftSource.value.trim()) { error.value = editorText('sourceRequired'); return }
          const bytes = new TextEncoder().encode(draftSource.value)
          if (bytes.length > 262144) { error.value = editorText('tooLarge'); return }
          saving.value = true
          error.value = ''
          try {
            const current = editorScript.value
            const renamed = Boolean(current && current.filename !== name)
            let replace = false
            if (current) {
              const latest = await host.invoke('list_scripts')
              if (!latest.scripts.some(script => script.id === current.id && script.hash === current.hash)) {
                throw new Error(editorText('changed'))
              }
              replace = latest.scripts.some(script => script.filename === name && script.id !== current.id)
            } else replace = scripts.value.some(script => script.filename === name)
            const save = async () => {
              const imported = await host.invoke('import_script', {
                filename: name,
                content: encode(bytes),
                replace: replace || Boolean(current && !renamed),
                ...(current && !renamed ? { expected_hash: current.hash } : {}),
              })
              if (renamed) await host.invoke('delete_script', { id: current.id })
              if (!alive) return
              editorOpen.value = false
              editorScript.value = null
              await refresh()
              if (imported.validation?.valid === false) error.value = tr('invalid', { error: imported.validation.error })
            }
            if (replace) await confirm(tr('replaceTitle'), tr('replaceText', { filename: name }), tr('replace'), save)
            else await save()
          } catch (failure) { if (alive) error.value = describe(failure) }
          finally { if (alive) saving.value = false }
        }
        async function importFiles(event) {
          const files = [...event.target.files]
          event.target.value = ''
          importing.value = true
          const errors = []
          for (const file of files) {
            if (!alive) break
            if (!file.name.toLowerCase().endsWith('.txt')) { errors.push(tr('invalidName', { filename: file.name })); continue }
            if (!file.size || file.size > 262144) { errors.push(tr('tooLarge', { filename: file.name })); continue }
            const replace = scripts.value.some(script => script.filename === file.name)
            try {
              const upload = async () => {
                const content = encode(new Uint8Array(await file.arrayBuffer()))
                const imported = await host.invoke('import_script', { filename: file.name, content, replace })
                if (imported.validation?.valid === false) errors.push(tr('invalid', { error: imported.validation.error }))
                await refresh()
              }
              if (replace) await confirm(tr('replaceTitle'), tr('replaceText', { filename: file.name }), tr('replace'), upload)
              else await upload()
            } catch (failure) { errors.push(`${file.name}: ${describe(failure)}`) }
          }
          if (alive) { importing.value = false; error.value = errors.join('\n') }
        }
        async function fileAction(script, kind) {
          try {
            if (kind === 'edit') {
              await beginEdit(script)
            } else if (kind === 'delete') {
              await confirm(tr('deleteTitle'), tr('deleteText', { filename: script.filename }), tr('delete'), async () => {
                await host.invoke('delete_script', { id: script.id })
                await refresh()
              })
            } else {
              const file = await host.invoke('download_script', { id: script.id })
              const bytes = Uint8Array.from(atob(file.content), c => c.charCodeAt(0))
              const url = URL.createObjectURL(new Blob([bytes], { type: 'text/plain' }))
              const anchor = document.createElement('a'); anchor.href = url; anchor.download = file.filename
              anchor.click(); window.setTimeout(() => URL.revokeObjectURL(url), 1000)
            }
          } catch (failure) { if (alive) error.value = describe(failure) }
        }
        onMounted(async () => {
          await refresh()
          if (alive) timer = window.setTimeout(poll, 400)
        })
        onBeforeUnmount(() => {
          alive = false
          generation++
          actionEpoch++
          window.clearTimeout(timer)
          unsubscribeReports?.()
          unsubscribeText?.()
          restoreRecordingTool?.()
          restoreRecordingTool = null
          for (const cancel of confirmations) cancel()
        })
        return () => h('div', { class: 'hid-macro' }, [
          h('header', { class: 'hid-macro-head' }, [
            h('input', { ref: input, type: 'file', multiple: true, accept: '.txt,text/plain', style: { display: 'none' }, onChange: importFiles }),
            h(NButton, { disabled: importing.value, onClick: beginNew }, { default: () => editorText('create') }),
            inToolbox
              ? h(NButton, { disabled: importing.value || busy.value || recording.value, onClick: beginRecordingSetup }, { default: () => editorText('record') })
              : h(NButton, { tag: 'a', href: '#/' }, { default: () => pageText('recording') }),
            h(NButton, { loading: importing.value, disabled: importing.value, onClick: () => input.value?.click() }, { icon: () => h(icons.Upload, { size: 16 }), default: () => tr('import') }),
          ]),
          inToolbox ? null : h('p', { class: 'hid-macro-hint' }, pageText('hint')),
          error.value ? h(NAlert, { type: 'error', showIcon: false, style: { whiteSpace: 'pre-wrap' } }, { default: () => [error.value, h(NButton, { size: 'small', onClick: refresh }, { default: () => tr('retry') })] }) : null,
          loading.value ? h(NSpin) : scripts.value.length
            ? h('ul', { class: 'hid-macro-list' }, scripts.value.map(script => h(ScriptRow, { key: script.id, script, busy: busy.value || pending.value, active: busy.value && status.value.script_id === script.id, run: file => action('run_script', { id: file.id, hash: file.hash }), actions: fileAction })))
            : h(NEmpty, { description: tr('empty') }),
          h(TaskStatus, { status: status.value, busy: busy.value, pending: pending.value, stop: () => action('stop_run', { run_id: status.value.run_id }), resume: () => action('continue_run', { run_id: status.value.run_id }) }),
          h(MiniWindow, {
            host, key: 'editor', open: editorOpen.value,
            title: editorScript.value ? editorText('edit') : editorText('create'), width: 440, height: 430,
            onClose: () => { editorOpen.value = false; error.value = '' },
          }, {
            default: () => h(MacroEditor, {
              filename: draftName.value, source: draftSource.value, saving: saving.value,
              hint: '',
              setFilename: value => { draftName.value = value }, setSource: value => { draftSource.value = value },
              save: saveDraft, cancel: () => { editorOpen.value = false; error.value = '' },
            }),
          }),
          h(MiniWindow, {
            host, resizable: false, maximizable: false, height: 344, key: 'record', open: recordOpen.value,
            title: editorText('recordTitle'), width: 420,
            onClose: () => { if (recording.value) stopRecording(); else recordOpen.value = false },
          }, {
            default: () => h('section', { class: 'hid-macro-record-setup' }, [
              h('div', { class: 'hid-macro-record-intro' }, [
                h('span', { class: 'hid-macro-record-symbol', 'aria-hidden': 'true' }, [h(icons.Keyboard, { size: 24 })]),
                h('div', [
                  h('h3', editorText('recordHeading')),
                  h('p', editorText('recordIntro')),
                ]),
              ]),
              h('div', { class: 'hid-macro-record-option' }, [
                h(NCheckbox, { checked: keepMovement.value, 'aria-describedby': 'hid-macro-movement-hint', onUpdateChecked: value => { keepMovement.value = value } }, { default: () => editorText('keepMovement') }),
                h('p', { id: 'hid-macro-movement-hint' }, editorText(keepMovement.value ? 'movementHint' : 'compactHint')),
              ]),
              h('div', { class: 'hid-macro-record-notes' }, [
                h('p', [h(icons.Info, { size: 14, 'aria-hidden': 'true' }), editorText('pageHint')]),
                h('p', [h(icons.TextCursorInput, { size: 14, 'aria-hidden': 'true' }), editorText('textHint')]),
                h('p', [h(icons.KeyRound, { size: 14, 'aria-hidden': 'true' }), editorText('recordingHint')]),
              ]),
              h('div', { class: 'hid-macro-editor-actions' }, [
                h(NButton, { onClick: () => { recordOpen.value = false } }, { default: () => editorText('cancel') }),
                h(NButton, { type: 'primary', loading: startingRecording.value, onClick: startRecording }, { icon: () => h(icons.Circle, { size: 12, fill: 'currentColor', 'aria-hidden': 'true' }), default: () => editorText('startRecording') }),
              ]),
            ]),
          }),
        ])
      },
    }),
  }
  if (inToolbox) toolbox.register('hid-macro', 'scripts', definition)
  else runtime.register('hid-macro', definition)
})()
