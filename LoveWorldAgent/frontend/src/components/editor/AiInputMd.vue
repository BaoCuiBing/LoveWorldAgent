<template>
    <div class="ai-input-wrap" :class="{ empty: !hasContent }" @mousedown="onWrapMousedown">
        <div
            ref="editorRef"
            class="ai-input-editor"
            contenteditable="true"
            role="textbox"
            aria-multiline="true"
            spellcheck="false"
            :data-placeholder="placeholder"
            @input="onDomInput"
            @keydown="onDomKeydown"
            @keyup="saveSelection"
            @mouseup="saveSelection"
            @focus="saveSelection"
            @paste="onPaste"
            @click="onEditorClick"
        />
    </div>
</template>

<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { fileIconOf, ICON_CODE, ICON_FILE, ICON_FOLDER } from '../../assets/fileIcons'
import { parseRichSegments } from '../../utils/inputHelpers'

const props = defineProps({
    modelValue: { type: String, default: '' },
    placeholder: { type: String, default: '' },
    knownSkills: { type: Array, default: () => [] },
})
const emit = defineEmits(['update:modelValue', 'input', 'keydown', 'click'])

const editorRef = ref(null)
let lastSerialized = ''
let savedRange = null
let syncingFromDom = false

const hasContent = computed(() => Boolean(props.modelValue))

const iconHtmlFor = (seg) => {
    if (seg.kind === 'file' || seg.kind === 'folder') {
        const src = fileIconOf(seg.path || seg.label, seg.kind === 'folder' ? 'dir' : 'file') || (seg.kind === 'folder' ? ICON_FOLDER : ICON_FILE)
        return `<img class="ai-chip-icon" src="${src}" alt="" />`
    }
    if (seg.kind === 'workspace') return `<img class="ai-chip-icon" src="${ICON_FOLDER}" alt="" />`
    if (seg.kind === 'web') return `<span class="ai-chip-glyph" aria-hidden="true">🌐</span>`
    if (seg.kind === 'command') return `<span class="ai-chip-glyph" aria-hidden="true">⌘</span>`
    return `<img class="ai-chip-icon" src="${ICON_CODE}" alt="" />`
}

const createChipNode = (seg) => {
    const span = document.createElement('span')
    span.className = `ai-chip kind-${seg.kind}`
    span.setAttribute('contenteditable', 'false')
    span.dataset.token = seg.token
    span.title = seg.title || seg.token
    span.innerHTML = `${iconHtmlFor(seg)}<span class="ai-chip-label"></span>`
    const labelEl = span.querySelector('.ai-chip-label')
    if (labelEl) labelEl.textContent = seg.label
    if ((seg.kind === 'file' || seg.kind === 'folder') && seg.path && seg.path !== seg.label) {
        const sub = document.createElement('span')
        sub.className = 'ai-chip-sub'
        sub.textContent = seg.path
        span.appendChild(sub)
    }
    return span
}

const serializeNode = (node) => {
    if (!node) return ''
    if (node.nodeType === Node.TEXT_NODE) return (node.nodeValue || '').replace(/\u00A0/g, ' ').replace(/\u200B/g, '')
    if (node.nodeType !== Node.ELEMENT_NODE) return ''
    if (node.classList && node.classList.contains('ai-chip')) return node.dataset.token || ''
    if (node.tagName === 'BR') return '\n'
    let out = ''
    node.childNodes.forEach((child) => { out += serializeNode(child) })
    if ((node.tagName === 'DIV' || node.tagName === 'P') && node !== editorRef.value) out += '\n'
    return out
}

const serializeEditor = () => {
    const el = editorRef.value
    if (!el) return ''
    let raw = ''
    el.childNodes.forEach((child, idx) => {
        if (child.nodeType === Node.ELEMENT_NODE && (child.tagName === 'DIV' || child.tagName === 'P')) {
            if (idx > 0 && !raw.endsWith('\n')) raw += '\n'
            let inner = ''
            child.childNodes.forEach((sub) => { inner += serializeNode(sub) })
            raw += inner
            return
        }
        raw += serializeNode(child)
    })
    return raw.replace(/\n$/, '')
}

const renderFromText = (value) => {
    const el = editorRef.value
    if (!el) return
    el.innerHTML = ''
    const text = String(value || '')
    lastSerialized = text
    if (!text) return
    const segments = parseRichSegments(text, props.knownSkills)
    const frag = document.createDocumentFragment()
    segments.forEach((seg) => {
        if (seg.type === 'chip') {
            frag.appendChild(createChipNode(seg))
            return
        }
        const chunk = seg.type === 'attachment' ? seg.token : seg.value
        const lines = String(chunk || '').split('\n')
        lines.forEach((line, i) => {
            if (line) frag.appendChild(document.createTextNode(line))
            if (i < lines.length - 1) frag.appendChild(document.createElement('br'))
        })
    })
    el.appendChild(frag)
}

const saveSelection = () => {
    const el = editorRef.value
    const sel = window.getSelection()
    if (!el || !sel || sel.rangeCount === 0) return
    const range = sel.getRangeAt(0)
    if (el.contains(range.startContainer)) savedRange = range.cloneRange()
}

const focus = () => {
    const el = editorRef.value
    if (!el) return
    el.focus()
    const sel = window.getSelection()
    if (!sel) return
    if (savedRange && el.contains(savedRange.startContainer)) {
        sel.removeAllRanges()
        sel.addRange(savedRange)
    } else {
        const range = document.createRange()
        range.selectNodeContents(el)
        range.collapse(false)
        sel.removeAllRanges()
        sel.addRange(range)
        savedRange = range.cloneRange()
    }
}

const getCaretOffset = () => {
    const el = editorRef.value
    if (!el) return 0
    const sel = window.getSelection()
    const range = sel && sel.rangeCount > 0 && el.contains(sel.getRangeAt(0).startContainer) ? sel.getRangeAt(0) : savedRange
    if (!range || !el.contains(range.startContainer)) return serializeEditor().length
    let offset = 0
    let done = false
    const walk = (node) => {
        if (done) return
        if (node === range.startContainer) {
            if (node.nodeType === Node.TEXT_NODE) {
                offset += (node.nodeValue || '').slice(0, range.startOffset).replace(/\u00A0/g, ' ').replace(/\u200B/g, '').length
                done = true
                return
            }
            const children = Array.from(node.childNodes)
            for (let i = 0; i < Math.min(range.startOffset, children.length); i += 1) walk(children[i])
            done = true
            return
        }
        if (node.nodeType === Node.TEXT_NODE) {
            offset += (node.nodeValue || '').replace(/\u00A0/g, ' ').replace(/\u200B/g, '').length
            return
        }
        if (node.nodeType === Node.ELEMENT_NODE) {
            if (node.classList && node.classList.contains('ai-chip')) {
                offset += (node.dataset.token || '').length
                return
            }
            if (node.tagName === 'BR') {
                offset += 1
                return
            }
            if ((node.tagName === 'DIV' || node.tagName === 'P') && node !== el && node.previousSibling) offset += 1
            for (const child of Array.from(node.childNodes)) {
                walk(child)
                if (done) return
            }
        }
    }
    walk(el)
    return offset
}

const setCaretOffset = (targetOffset) => {
    const el = editorRef.value
    if (!el) return
    const sel = window.getSelection()
    if (!sel) return
    let remaining = Math.max(0, targetOffset)
    const range = document.createRange()
    let placed = false
    const walk = (node) => {
        if (placed) return
        if (node.nodeType === Node.TEXT_NODE) {
            const len = (node.nodeValue || '').replace(/\u00A0/g, ' ').replace(/\u200B/g, '').length
            if (remaining <= len) {
                range.setStart(node, remaining)
                range.collapse(true)
                placed = true
                return
            }
            remaining -= len
            return
        }
        if (node.nodeType === Node.ELEMENT_NODE) {
            if (node.classList && node.classList.contains('ai-chip')) {
                const len = (node.dataset.token || '').length
                if (remaining <= len && node.parentNode) {
                    const idx = Array.prototype.indexOf.call(node.parentNode.childNodes, node) + (remaining > 0 ? 1 : 0)
                    range.setStart(node.parentNode, idx)
                    range.collapse(true)
                    placed = true
                    return
                }
                remaining -= len
                return
            }
            if (node.tagName === 'BR') {
                if (remaining <= 1 && node.parentNode) {
                    const idx = Array.prototype.indexOf.call(node.parentNode.childNodes, node) + (remaining > 0 ? 1 : 0)
                    range.setStart(node.parentNode, idx)
                    range.collapse(true)
                    placed = true
                    return
                }
                remaining -= 1
                return
            }
            for (const child of Array.from(node.childNodes)) {
                walk(child)
                if (placed) return
            }
        }
    }
    walk(el)
    if (!placed) {
        range.selectNodeContents(el)
        range.collapse(false)
    }
    sel.removeAllRanges()
    sel.addRange(range)
    savedRange = range.cloneRange()
}

const getCaretCoords = (container) => {
    const el = editorRef.value
    const host = container || (el && el.closest('.input-message')) || (el && el.parentElement)
    if (!el || !host) return null
    const hostRect = host.getBoundingClientRect()
    const elRect = el.getBoundingClientRect()
    const sel = window.getSelection()
    if (sel && sel.rangeCount > 0 && el.contains(sel.getRangeAt(0).startContainer)) {
        const range = sel.getRangeAt(0).cloneRange()
        range.collapse(true)
        const rects = range.getClientRects()
        const rect = rects.length ? rects[0] : range.getBoundingClientRect()
        if (rect && (rect.left || rect.top || rect.height)) {
            return { left: rect.left - hostRect.left, top: rect.top - hostRect.top, maxLeft: Math.max(4, hostRect.width - 224) }
        }
    }
    return { left: elRect.left - hostRect.left + 6, top: elRect.top - hostRect.top + 6, maxLeft: Math.max(4, hostRect.width - 224) }
}

const syncAndEmit = (nextCaret) => {
    const text = serializeEditor()
    lastSerialized = text
    syncingFromDom = true
    emit('update:modelValue', text)
    nextTick(() => {
        syncingFromDom = false
        if (typeof nextCaret === 'number') {
            focus()
            setCaretOffset(nextCaret)
        }
        emit('input', text)
    })
}

const replaceRangeText = (startOffset, endOffset, insertedText, asChip = false) => {
    const current = serializeEditor()
    const before = current.slice(0, startOffset)
    const after = current.slice(endOffset)
    const tokenWithSpace = asChip ? `${insertedText}${after.startsWith(' ') ? '' : ' '}` : insertedText
    const nextText = `${before}${tokenWithSpace}${after}`
    const nextCaret = before.length + tokenWithSpace.length
    renderFromText(nextText)
    lastSerialized = nextText
    syncingFromDom = true
    emit('update:modelValue', nextText)
    nextTick(() => {
        syncingFromDom = false
        focus()
        setCaretOffset(nextCaret)
    })
}

const insertText = (value) => {
    const caret = getCaretOffset()
    replaceRangeText(caret, caret, String(value || ''), false)
}

const insertChip = (token) => {
    const caret = getCaretOffset()
    replaceRangeText(caret, caret, String(token || '').trim(), true)
}

const insertTokenReplacingSlash = (token) => {
    const current = serializeEditor()
    const caret = getCaretOffset()
    const start = current.slice(0, caret).endsWith('/') ? caret - 1 : caret
    replaceRangeText(start, caret, String(token || '').trim(), true)
}

const onDomInput = () => {
    saveSelection()
    syncAndEmit()
}

const removeChipAdjacent = (direction) => {
    const el = editorRef.value
    const sel = window.getSelection()
    if (!el || !sel || !sel.isCollapsed || sel.rangeCount === 0) return false
    const range = sel.getRangeAt(0)
    if (!el.contains(range.startContainer)) return false
    let targetChip = null
    if (range.startContainer.nodeType === Node.TEXT_NODE) {
        const textNode = range.startContainer
        if (direction === 'back' && range.startOffset === 0 && textNode.previousSibling?.classList?.contains('ai-chip')) {
            targetChip = textNode.previousSibling
        } else if (direction === 'del' && range.startOffset === textNode.length && textNode.nextSibling?.classList?.contains('ai-chip')) {
            targetChip = textNode.nextSibling
        }
    } else if (range.startContainer === el || range.startContainer.nodeType === Node.ELEMENT_NODE) {
        const children = range.startContainer.childNodes
        const idx = direction === 'back' ? range.startOffset - 1 : range.startOffset
        if (idx >= 0 && idx < children.length && children[idx]?.classList?.contains('ai-chip')) targetChip = children[idx]
    }
    if (!targetChip) return false
    targetChip.remove()
    syncAndEmit()
    return true
}

const onDomKeydown = (event) => {
    if (event.key === 'Backspace' && removeChipAdjacent('back')) {
        event.preventDefault()
        return
    }
    if (event.key === 'Delete' && removeChipAdjacent('del')) {
        event.preventDefault()
        return
    }
    emit('keydown', event)
}

const onPaste = (event) => {
    event.preventDefault()
    const plain = (event.clipboardData && event.clipboardData.getData('text/plain')) || ''
    if (!plain) return
    insertText(plain)
}

const onWrapMousedown = (event) => {
    if (event.target === event.currentTarget) {
        event.preventDefault()
        focus()
    }
}

const onEditorClick = (event) => {
    saveSelection()
    emit('click', event)
}

watch(() => props.modelValue, (val) => {
    const next = String(val || '')
    if (syncingFromDom || next === lastSerialized) return
    renderFromText(next)
})

watch(() => props.knownSkills, () => {
    const cur = serializeEditor()
    if (cur) renderFromText(cur)
}, { deep: true })

onMounted(() => renderFromText(props.modelValue))

defineExpose({ focus, getCaretOffset, setCaretOffset, getCaretCoords, insertText, insertChip, insertTokenReplacingSlash, replaceRangeText })
</script>

<style scoped>
.ai-input-wrap { position: relative; min-height: 46px; max-height: 150px; overflow-y: auto; padding: 6px 4px 10px; cursor: text; }
.ai-input-editor { min-height: 36px; outline: none; font-size: 13px; line-height: 1.75; color: var(--foreground); white-space: pre-wrap; word-break: break-word; }
.ai-input-wrap.empty .ai-input-editor::before { content: attr(data-placeholder); color: var(--muted-foreground); pointer-events: none; position: absolute; left: 4px; top: 6px; right: 4px; white-space: pre-wrap; }
.ai-input-editor :deep(.ai-chip) { display: inline-flex; align-items: center; gap: 4px; max-width: 280px; height: 22px; margin: 0 2px; padding: 0 7px; border: 1px solid var(--border); border-radius: 6px; background: color-mix(in srgb, var(--primary) 12%, var(--muted)); color: var(--foreground); font-size: 12px; line-height: 20px; vertical-align: middle; user-select: none; }
.ai-input-editor :deep(.ai-chip.kind-command),
.ai-input-editor :deep(.ai-chip.kind-skill) { border-color: color-mix(in srgb, var(--primary) 42%, var(--border)); background: color-mix(in srgb, var(--primary) 16%, transparent); color: var(--primary); font-weight: 500; }
.ai-input-editor :deep(.ai-chip.kind-workspace),
.ai-input-editor :deep(.ai-chip.kind-web) { background: color-mix(in srgb, #22c55e 12%, var(--muted)); border-color: color-mix(in srgb, #22c55e 32%, var(--border)); }
.ai-input-editor :deep(.ai-chip-icon) { flex: none; width: 13px; height: 13px; display: block; }
.ai-input-editor :deep(.ai-chip-glyph) { flex: none; font-size: 11px; line-height: 1; }
.ai-input-editor :deep(.ai-chip-label) { flex: none; max-width: 140px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ai-input-editor :deep(.ai-chip-sub) { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 10px; color: var(--muted-foreground); }
</style>
