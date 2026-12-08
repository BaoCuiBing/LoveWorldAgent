<template>
    <Dialog :open="open" @update:open="(value) => emit('update:open', value)">
        <DialogContent class="pick-folder w-[560px] max-w-[calc(100vw-32px)]">
            <DialogHeader class="pick-head">
                <DialogTitle class="pick-title">选择项目目录</DialogTitle>
                <DialogDescription class="pick-desc">浏览本机目录，选择后作为项目根与文件/命令工具的白名单目录。</DialogDescription>
            </DialogHeader>
            <div class="path-row">
                <Button size="sm" variant="secondary" :disabled="!parent" @click="enter(parent)">上级</Button>
                <Input :model-value="current" readonly class="path-input" aria-label="当前目录" />
                <Button size="sm" variant="secondary" :loading="loading" @click="reload">刷新</Button>
            </div>
            <div v-if="error" class="pick-error">{{ error }}</div>
            <div class="dir-list">
                <button v-for="entry in entries" :key="entry.path" type="button" class="dir-row" @click="enter(entry.path)">
                    <Folder class="dir-icon" :size="15" />
                    <span class="dir-name">{{ entry.name }}</span>
                </button>
                <div v-if="!loading && !entries.length" class="dir-empty">当前目录没有子目录</div>
            </div>
            <DialogFooter class="pick-foot">
                <Button variant="secondary" @click="emit('update:open', false)">取消</Button>
                <Button :disabled="!current" @click="choose">选择当前目录</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>

<script setup>
import { ref, watch } from 'vue'
import { Folder } from 'lucide-vue-next'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '../../components/shadcn_ui/ui/dialog'
import { Button } from '../../components/shadcn_ui/ui/button'
import { Input } from '../../components/shadcn_ui/ui/input'
import { browseProject } from '../../api/request_data'
const props = defineProps({ open: { type: Boolean, default: false }, path: { type: String, default: '' } })
const emit = defineEmits(['update:open', 'select'])
const current = ref('')
const parent = ref('')
const entries = ref([])
const loading = ref(false)
const error = ref('')
const enter = (path) => { if (path) load(path) }
const reload = () => { if (current.value) load(current.value) }
const choose = () => { if (current.value) { emit('select', current.value); emit('update:open', false) } }
async function load(path) {
    loading.value = true
    error.value = ''
    try {
        const data = await browseProject(path || '/')
        current.value = String(data.path || '/')
        parent.value = String(data.parent || '')
        entries.value = Array.isArray(data.entries) ? data.entries : []
    } catch (err) {
        error.value = `读取目录失败：${err.message}`
        entries.value = []
    } finally {
        loading.value = false
    }
}
watch(() => props.open, (value) => {
    if (!value) return
    const start = String(props.path || '').trim()
    load(start || '/')
}, { immediate: true })
</script>

<style scoped>
.pick-folder { gap: 10px; }
.pick-head { text-align: left; }
.pick-title { font-size: 15px; font-weight: 600; }
.pick-desc { font-size: 12px; }
.path-row { display: flex; align-items: center; gap: 8px; }
.path-input { flex: 1; font-size: 12px; }
.pick-error { padding: 6px 10px; border-radius: 6px; background: color-mix(in srgb, #e6a23c 12%, transparent); color: #e6a23c; font-size: 12px; }
.dir-list { display: flex; flex-direction: column; gap: 2px; height: 300px; overflow-y: auto; padding: 4px; border: 1px solid var(--border); border-radius: 8px; }
.dir-row { display: flex; align-items: center; gap: 8px; width: 100%; height: 32px; padding: 0 10px; border: none; border-radius: 6px; background: transparent; color: var(--foreground); font-size: 13px; text-align: left; cursor: pointer; }
.dir-row:hover { background: var(--accent); }
.dir-icon { flex: none; color: #e6a23c; }
.dir-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.dir-empty { padding: 16px; color: var(--muted-foreground); font-size: 12px; text-align: center; }
.pick-foot { display: flex; justify-content: flex-end; gap: 8px; }
</style>