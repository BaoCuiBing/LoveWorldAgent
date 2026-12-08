<template>
    <div class="be-root">
        <div class="be-section">
            <div class="be-title">内置浏览器</div>
            <div class="panel-card be-card">
                <div class="be-row">
                    <div class="be-row-main">
                        <div class="be-row-label">启用内置浏览器</div>
                        <div class="be-row-desc">关闭后不再注册浏览器工具；已打开的浏览器窗口不会被强制结束，仅对后续会话生效</div>
                    </div>
                    <Switch v-model="form.enabled" @update:model-value="save" />
                </div>
                <div class="be-row">
                    <div class="be-row-main">
                        <div class="be-row-label">自动截图</div>
                        <div class="be-row-desc">浏览器操作后自动截取屏幕截图，仅用于展示，不消耗 Token</div>
                    </div>
                    <Switch v-model="form.auto_screenshot" @update:model-value="save" />
                </div>
            </div>
        </div>
        <div class="be-section">
            <div class="panel-card be-card">
                <div class="be-row">
                    <div class="be-row-main">
                        <div class="be-row-label">截图文件</div>
                        <div class="be-row-desc">清空浏览器操作产生的本地截图</div>
                    </div>
                    <Button size="sm" variant="outline" class="be-danger" :disabled="clearing" @click="clearShots">
                        <LoaderCircle v-if="clearing" class="animate-spin" :size="14" />
                        <span>清除截图文件</span>
                    </Button>
                </div>
            </div>
        </div>
    </div>
</template>

<script setup>
import { onMounted, reactive, ref } from 'vue'
import { LoaderCircle } from 'lucide-vue-next'
import { Button } from '../../../components/shadcn_ui/ui/button'
import { Switch } from '../../../components/shadcn_ui/ui/switch'
import { toast } from '../../../components/shadcn_ui/lib/useToast'
import { confirm } from '../../../components/shadcn_ui/lib/useConfirm'
import { clearScreenshots, getBrowserSettings, saveBrowserSettings } from '../../../api/request_data'
const emit = defineEmits(['open-browser'])
const form = reactive({ auto_screenshot: true, enabled: true })
const clearing = ref(false)
const load = async () => {
    try {
        const data = await getBrowserSettings()
        Object.keys(form).forEach((key) => {
            if (data[key] !== undefined) form[key] = data[key]
        })
    } catch (err) {
        toast.error(`读取浏览器设置失败：${err.message}`)
    }
}
const save = async () => {
    try {
        const saved = await saveBrowserSettings({ ...form })
        Object.keys(form).forEach((key) => {
            if (saved[key] !== undefined) form[key] = saved[key]
        })
        toast.success('浏览器设置已保存')
        emit('open-browser', { action: 'settings-saved' })
    } catch (err) {
        toast.error(`保存浏览器设置失败：${err.message}`)
    }
}
const clearShots = async () => {
    const ok = await confirm({ title: '清除截图', description: '将删除浏览器产生的全部本地截图文件，是否继续？', confirmText: '清除', destructive: true })
    if (!ok) return
    clearing.value = true
    try {
        const res = await clearScreenshots()
        if (res.ok) toast.success(`已清除 ${res.data.deleted} 张截图`)
        else toast.error('清除截图失败')
    } catch (err) {
        toast.error(`清除截图失败：${err.message}`)
    } finally {
        clearing.value = false
    }
}
onMounted(load)
</script>

<style scoped>
.be-root { display: flex; flex-direction: column; gap: 18px; }
.be-section { display: flex; flex-direction: column; gap: 8px; }
.be-title { font-size: 14px; font-weight: 600; }
.be-card { display: flex; flex-direction: column; overflow: hidden; }
.be-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 14px 16px; }
.be-row + .be-row { border-top: 1px solid var(--border); }
.be-row-main { flex: 1; display: flex; flex-direction: column; gap: 4px; min-width: 0; }
.be-row-label { font-size: 13px; font-weight: 600; }
.be-row-desc { font-size: 12px; color: var(--muted-foreground); }
.be-danger { color: var(--destructive); border-color: var(--destructive); }
.be-import { display: flex; flex-direction: column; gap: 16px; }
.be-import-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.be-import-label { flex: none; font-size: 13px; font-weight: 600; }
.be-import-select { flex: 1; min-width: 0; }
</style>
