<template>
    <div class="deve-root">
        <div class="deve-head">
            <div class="deve-title">开发环境</div>
        </div>
        <div class="lang-card">
            <div v-for="lang in items" :key="lang.kind" class="lang-row">
                <span class="lang-name">{{ lang.name }}</span>
                <Select :model-value="selected[lang.kind]" :disabled="busy" @update:model-value="(value) => (selected[lang.kind] = value)">
                    <SelectTrigger class="lang-select" :aria-label="`${lang.name} 版本`">
                        <SelectValue placeholder="不安装" />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="none">不安装</SelectItem>
                        <SelectItem v-for="item in lang.versions" :key="item.version" :value="item.version" :disabled="!item.available">
                            <span class="ver-row">
                                <LoaderCircle v-if="isRunningVersion(lang.kind, item.version)" class="ver-spin" :size="13" />
                                <Check v-else-if="isLwaInstalled(lang.kind, item.version) || isSystemVersion(lang.kind, item.version)" class="ver-ok" :size="13" />
                                <span>{{ item.version }}</span>
                                <span v-if="!item.available" class="ver-off">源不可用</span>
                            </span>
                        </SelectItem>
                    </SelectContent>
                </Select>
                <span class="sys-version">{{ systemText(lang.kind) }}</span>
                <span class="row-action">
                    <Button v-if="isRunningLang(lang.kind)" size="sm" variant="secondary" disabled>
                        <LoaderCircle class="btn-spin" :size="13" />
                        <span>{{ runningTask.type === 'uninstall' ? '卸载中' : '安装中' }}</span>
                    </Button>
                    <Button v-else-if="selected[lang.kind] !== 'none'" size="sm" :variant="actionOf(lang.kind) === '卸载' ? 'secondary' : 'default'" :disabled="busy || actionOf(lang.kind) === '已安装' || actionOf(lang.kind) === '源不可用'" @click="onAction(lang)">
                        {{ actionOf(lang.kind) }}
                    </Button>
                    <span v-else class="row-placeholder">未选择</span>
                </span>
            </div>
        </div>
        <section class="log-card">
            <header class="log-head">
                <span class="log-title">安装日志</span>
                <div class="log-actions">
                    <Button size="sm" variant="secondary" @click="clearLog">清空</Button>
                    <Button size="sm" variant="secondary" @click="copyLog">复制</Button>
                    <Button v-if="failed" size="sm" :disabled="busy" @click="retry">重试</Button>
                </div>
            </header>
            <pre ref="logRef" class="log-view">{{ logText || '暂无日志' }}</pre>
        </section>
    </div>
</template>

<script setup>
import { computed, nextTick, onMounted, reactive, ref, watch } from 'vue'
import { Check, LoaderCircle } from 'lucide-vue-next'
import { Button } from '../../components/shadcn_ui/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../../components/shadcn_ui/ui/select'
import { confirm } from '../../components/shadcn_ui/lib/useConfirm'
import { toast } from '../../components/shadcn_ui/lib/useToast'
import { installDeveEnviron, listDeveEnvironVersions, streamDeveEnviron, uninstallDeveEnviron } from '../../api/request_data'
const STREAM_TIMEOUT = 30 * 60 * 1000
const items = ref([])
const installed = ref([])
const selected = reactive({})
const logText = ref('')
const logRef = ref(null)
const runningTask = ref(null)
const failed = ref(false)
const lastAction = ref(null)
let controller = null
let timer = null
const busy = computed(() => Boolean(runningTask.value))
const isRunningLang = (kind) => busy.value && runningTask.value.lang === kind
const isRunningVersion = (kind, version) => busy.value && runningTask.value.lang === kind && runningTask.value.version === version
const lwaSet = computed(() => new Set(installed.value.filter((item) => item.source === 'lwa').map((item) => `${item.lang}|${item.version}`)))
const systemMap = computed(() => Object.fromEntries(installed.value.filter((item) => item.source === 'system').map((item) => [item.lang, item.version])))
const isLwaInstalled = (lang, version) => lwaSet.value.has(`${lang}|${version}`)
const isSystemVersion = (lang, version) => String(systemMap.value[lang] || '') === version
const systemText = (lang) => (systemMap.value[lang] ? `系统：${systemMap.value[lang]}` : '')
const actionOf = (lang) => {
    const version = selected[lang]
    if (!version || version === 'none') return ''
    const info = items.value.find((item) => item.kind === lang)?.versions?.find((item) => item.version === version)
    if (!info || !info.available) return '源不可用'
    if (isLwaInstalled(lang, version)) return '卸载'
    if (isSystemVersion(lang, version)) return '已安装'
    return '安装'
}
const load = async () => {
    try {
        const data = await listDeveEnvironVersions()
        items.value = (data && data.items) || []
        installed.value = (data && data.installed) || []
        for (const lang of items.value) { if (!selected[lang.kind]) selected[lang.kind] = 'none' }
    } catch (err) {
        toast.error(`读取开发环境失败：${err.message}`)
    }
}
const appendLog = (line) => { logText.value += `${line}\n` }
const scrollLog = () => {
    nextTick(() => { if (logRef.value) logRef.value.scrollTop = logRef.value.scrollHeight })
}
watch(logText, scrollLog)
const stopTimer = () => { if (timer) clearTimeout(timer); timer = null }
const finish = async () => {
    stopTimer()
    runningTask.value = null
    await load()
}
const runTask = async (action) => {
    lastAction.value = action
    failed.value = false
    runningTask.value = action
    logText.value = ''
    const call = action.type === 'uninstall' ? uninstallDeveEnviron : installDeveEnviron
    try {
        const data = await call(action.lang, action.version)
        if (!data || !data.task_id) throw new Error((data && data.message) || '任务创建失败')
        controller = new AbortController()
        timer = setTimeout(() => {
            appendLog('[failed] 日志流超时，已停止等待，请刷新后重试')
            failed.value = true
            if (controller) controller.abort()
        }, STREAM_TIMEOUT)
        await streamDeveEnviron(data.task_id, (line) => {
            appendLog(line)
            if (line.startsWith('[done]') || line.startsWith('[failed]')) {
                failed.value = line.startsWith('[failed]')
                if (controller) controller.abort()
            }
        }, controller.signal)
    } catch (err) {
        if (err.name !== 'AbortError') { appendLog(`[failed] ${err.message}`); failed.value = true }
    } finally {
        controller = null
        await finish()
    }
}
const onAction = async (lang) => {
    const version = selected[lang.kind]
    if (!version || version === 'none' || busy.value) return
    const action = actionOf(lang.kind)
    if (action === '卸载') {
        const ok = await confirm({ title: '卸载确认', description: `卸载 ${lang.name} ${version}？将删除 /opt/lwa-dev 中的安装目录与版本化软链。`, confirmText: '卸载', destructive: true })
        if (!ok) return
        await runTask({ type: 'uninstall', lang: lang.kind, version, name: lang.name })
        return
    }
    if (action === '安装') await runTask({ type: 'install', lang: lang.kind, version, name: lang.name })
}
const retry = async () => {
    if (!lastAction.value || busy.value) return
    const action = { ...lastAction.value }
    if (action.type === 'uninstall') {
        const ok = await confirm({ title: '重试卸载', description: `再次卸载 ${action.name} ${action.version}？`, confirmText: '卸载', destructive: true })
        if (!ok) return
    }
    await runTask(action)
}
const clearLog = () => { logText.value = '' }
const copyLog = async () => {
    try { await navigator.clipboard.writeText(logText.value || ''); toast.success('日志已复制') } catch { toast.error('复制失败') }
}
onMounted(load)
</script>

<style scoped>
.deve-root { display: flex; flex-direction: column; gap: 12px; min-height: 0; }
.deve-head { display: flex; flex-direction: column; gap: 4px; }
.deve-title { font-size: 15px; font-weight: 600; }
.lang-card { display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; }
.lang-row { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 12px; }
.lang-row + .lang-row { border-top: 1px solid var(--border); }
.lang-name { flex: none; width: 76px; font-size: 13px; font-weight: 600; }
.lang-select { flex: none; width: 176px; height: 30px; }
.ver-row { display: inline-flex; align-items: center; gap: 6px; }
.ver-ok { color: #22c55e; }
.ver-off { color: var(--muted-foreground); font-size: 11px; }
.ver-spin, .btn-spin { color: var(--muted-foreground); animation: ver-rotate 0.9s linear infinite; }
@keyframes ver-rotate { to { transform: rotate(360deg); } }
.sys-version { flex: none; width: 100px; overflow: hidden; color: var(--muted-foreground); font-size: 11px; text-align: right; white-space: nowrap; text-overflow: ellipsis; }
.row-action { flex: none; display: flex; align-items: center; justify-content: flex-end; width: 84px; }
.row-placeholder { color: var(--muted-foreground); font-size: 11px; }
.log-card { display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: 8px; overflow: hidden; }
.log-head { display: flex; align-items: center; justify-content: space-between; padding: 8px 12px; border-bottom: 1px solid var(--border); }
.log-title { font-size: 12px; font-weight: 600; }
.log-actions { display: flex; gap: 6px; }
.log-view { height: 190px; margin: 0; padding: 10px 12px; overflow: auto; background: #1e1e1e; color: #d4d4d4; font-size: 12px; line-height: 1.7; white-space: pre-wrap; word-break: break-all; }
</style>
