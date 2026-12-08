<template>
    <div class="tool-card kind-builtin" :class="{ open }">
        <div class="tool-head" role="button" tabindex="0" :aria-expanded="open" @click="toggle" @keydown.enter.prevent="toggle" @keydown.space.prevent="toggle">
            <component :is="iconOf" class="tool-icon" :size="14" />
            <span class="tool-title">{{ title }}</span>
            <span v-if="statusText" class="tool-status" :class="status">
                <Clock3 v-if="status === 'running'" :size="14" />
                <CircleX v-else-if="status === 'failed'" :size="14" />
                <TriangleAlert v-else-if="status === 'pending'" :size="14" />
                <CircleCheck v-else :size="14" />
                {{ statusText }}
            </span>
            <span v-if="summary" class="tool-summary">{{ summary }}</span>
            <span v-if="durationText" class="tool-duration">{{ durationText }}</span>
            <ChevronRight class="arrow" :class="{ open }" :size="12" />
        </div>
        <div v-if="open" class="tool-body">
            <div class="tool-section">
                <div class="tool-label">调用参数</div>
                <CodeEditor :model-value="argsText" language="json" read-only :height="codeHeight(argsText)" />
            </div>
            <div class="tool-section">
                <div class="tool-label" :class="{ bad: status === 'failed' }">返回结果</div>
                <CodeEditor :model-value="outputText" :language="resultLang" read-only :height="codeHeight(outputText)" />
            </div>
        </div>
    </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { ChevronRight, CircleCheck, CircleX, Clock3, Globe, TriangleAlert, Wrench } from 'lucide-vue-next'
import CodeEditor from '../editor/CodeEditor.vue'
import { STATUS_LABEL, argsOf, codeHeight, firstLine, formatDuration, formatValue, outputOf, resolveStatus, resultOutput, toolNameOf } from './toolPart'
const PREFIX_META = [
    { prefix: 'browser_', label: '浏览器', icon: Globe },
]
const GROUP_LABELS = {
    clipboard: '剪贴板', font: '字体', paragraph: '段落', styles: '样式', editing: '编辑',
    page: '页面', table: '表格', illustrations: '插图', media: '媒体', links: '链接', comments: '批注',
    header_footer: '页眉页脚', text: '文本', symbols: '符号', document_format: '文档格式', page_background: '页面背景',
    page_setup: '页面设置', arrange: '排列', toc: '目录', footnotes: '脚注', citations: '引文', captions: '题注',
    index: '索引', authorities: '引文目录', create: '创建', start_merge: '开始合并', fields: '域', preview: '预览',
    finish: '完成', proofing: '校对', language: '语言', chinese_conversion: '简繁转换', markup: '标记',
    track_changes: '修订', compare: '比较', protect: '保护', views: '视图', page_movement: '页面移动', show: '显示',
    zoom: '缩放', window: '窗口', properties: '属性', picture: '图片', table_design: '表设计', table_layout: '表格布局',
    shape: '形状', chart: '图表', smartart: 'SmartArt', equation: '公式', outline: '大纲',
    slides: '幻灯片', images: '图像', themes: '主题', customize: '自定义', transitions: '切换', animations: '动画',
    slideshow: '放映', record: '记录', review: '审阅', contextual: '上下文', system: '系统', document: '文档',
    read: '读取', where_am_i: '当前位置', alignment: '对齐', number: '数字', cells: '单元格', addins: '加载项',
    tables: '表格', charts: '图表', sparklines: '迷你图', filters: '筛选器', page_layout: '页面布局',
    formulas: '公式', data: '数据', workbook: '工作簿', sheet: '工作表', pivot: '透视表', slicer: '切片器',
}
const TOOL_LABELS = {
    browser_open: '打开页面',
    browser_navigate: '导航',
    browser_navigate_back: '后退',
    browser_tabs: '标签页',
    browser_snapshot: '页面快照',
    browser_read_text: '读取文本',
    browser_take_screenshot: '截图',
    browser_click: '点击',
    browser_hover: '悬停',
    browser_type: '输入',
    browser_select_option: '选择选项',
    browser_press_key: '按键',
    browser_get_attribute: '读取属性',
    browser_scroll: '滚动',
    browser_wait_for: '等待条件',
    browser_waiting_for_user_interaction: '等待用户操作',
    browser_evaluate: '执行脚本',
    browser_handle_dialog: '处理弹窗',
    browser_console_messages: '控制台日志',
    browser_network_requests: '网络请求',
    browser_state: '浏览器状态',
}
const props = defineProps({ part: { type: Object, required: true } })
const open = ref(false)
const toggle = () => { open.value = !open.value }
const status = computed(() => resolveStatus(props.part))
const statusText = computed(() => STATUS_LABEL[status.value] || '')
const durationText = computed(() => formatDuration(props.part.durationMs))
const rawName = computed(() => toolNameOf(props.part))
const prefixMeta = computed(() => PREFIX_META.find((item) => rawName.value.startsWith(item.prefix)) || null)
const iconOf = computed(() => (prefixMeta.value ? prefixMeta.value.icon : Wrench))
const actionLabel = computed(() => {
    const name = rawName.value
    if (!name) return ''
    if (Object.prototype.hasOwnProperty.call(TOOL_LABELS, name)) return TOOL_LABELS[name]
    const segments = name.replace(/^(browser|word|computer|ppt|excel|mobile)_/, '').split('_')
    const last = segments[segments.length - 1]
    if (GROUP_LABELS[last]) return GROUP_LABELS[last]
    return segments.join(' ')
})
const title = computed(() => {
    const prefix = prefixMeta.value ? prefixMeta.value.label : ''
    return [prefix, actionLabel.value].filter(Boolean).join(' · ') || rawName.value
})
const argsText = computed(() => formatValue(argsOf(props.part)))
const outputText = computed(() => resultOutput(outputOf(props.part)))
const resultLang = computed(() => {
    const raw = outputText.value.trim()
    if (!raw || !/^[{\[]/.test(raw)) return 'plaintext'
    try {
        JSON.parse(raw)
        return 'json'
    } catch {
        return 'plaintext'
    }
})
const summary = computed(() => {
    if (status.value === 'running') return ''
    if (status.value === 'failed') return firstLine(outputText.value) || '调用失败'
    return firstLine(outputText.value) || firstLine(argsText.value)
})
</script>

<style scoped>
.tool-card { width: 100%; max-width: 100%; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; font-size: 12px; background: var(--card); }
.tool-head { display: flex; align-items: center; gap: 6px; padding: 6px 10px; background: var(--muted); cursor: pointer; user-select: none; }
.tool-head:focus-visible { outline: 1px solid var(--primary); outline-offset: -1px; }
.tool-icon { flex: none; color: var(--muted-foreground); }
.tool-title { flex: none; max-width: 46%; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--foreground); font-weight: 600; }
.tool-status { display: inline-flex; align-items: center; gap: 3px; flex: none; color: var(--muted-foreground); }
.tool-status.running { color: var(--primary); }
.tool-status.success { color: #22c55e; }
.tool-status.failed { color: var(--destructive); }
.tool-status.pending { color: #f59e0b; }
.tool-summary { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted-foreground); }
.tool-duration { flex: none; color: var(--muted-foreground); font-size: 11px; font-family: Consolas, Menlo, 'Courier New', monospace; }
.arrow { flex: none; color: var(--muted-foreground); transition: transform 0.15s ease; }
.arrow.open { transform: rotate(90deg); }
.tool-body { padding: 8px 10px 10px; border-top: 1px solid var(--border); display: flex; flex-direction: column; gap: 8px; }
.tool-section { display: flex; flex-direction: column; gap: 4px; }
.tool-label { color: var(--muted-foreground); font-weight: 600; }
.tool-label.bad { color: var(--destructive); }
</style>
