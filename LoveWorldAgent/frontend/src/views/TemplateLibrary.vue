<template>
    <div class="page-root">
        <header class="page-head">
            <button class="back-btn" type="button" @click="$emit('back')">
                <ArrowLeft :size="15" />
                <span>返回</span>
            </button>
            <div class="page-title">模板库</div>
            <span class="page-count">{{ total }} 个模板</span>
        </header>
        <div class="page-body">
            <div class="toolbar">
                <div class="search-wrap">
                    <Search :size="14" />
                    <input v-model="keyword" class="search-input" placeholder="搜索模板名称、类型或亮点" />
                </div>
                <div class="cats">
                    <button v-for="cat in categories" :key="cat" class="cat-btn" :class="{ on: category === cat }" @click="selectCategory(cat)">{{ cat }}</button>
                </div>
            </div>
            <div v-if="loading" class="empty">正在读取模板…</div>
            <div v-else-if="!rows.length" class="empty">没有匹配的模板</div>
            <div v-else class="grid">
                <article v-for="item in rows" :key="item.id" class="card">
                    <div class="thumb" :style="item.thumbnail ? {} : { background: gradientOf(item.id) }">
                        <img v-if="item.thumbnail" class="thumb-img" :src="item.thumbnail" :alt="item.name" loading="lazy" />
                        <template v-else>
                            <span class="thumb-tag">{{ item.playable ? 'HTML' : '需构建' }}</span>
                            <span class="thumb-name">{{ item.name }}</span>
                        </template>
                    </div>
                    <div class="card-body">
                        <div class="card-head">
                            <span class="card-title" :class="{ link: item.playable }" :title="item.playable ? '点击预览模板' : '该模板为工程源码，暂不支持静态预览'" @click="openPreview(item)">{{ item.name }}</span>
                            <button class="star-btn" :class="{ on: favorites.has(item.id) }" :aria-label="favorites.has(item.id) ? '取消收藏' : '收藏'" @click.stop="toggleFavorite(item.id)">
                                <Star :size="14" :fill="favorites.has(item.id) ? 'currentColor' : 'none'" />
                            </button>
                        </div>
                        <div class="card-desc">{{ item.highlight || item.type }}</div>
                        <div class="card-foot">
                            <span class="card-cat">{{ item.category }}</span>
                            <span class="card-count">{{ item.files }} 个文件</span>
                        </div>
                    </div>
                </article>
            </div>
            <div v-if="pages > 1" class="pager">
                <Button size="sm" variant="secondary" :disabled="page <= 1 || loading" @click="goPage(page - 1)">上一页</Button>
                <span class="pager-text">第 {{ page }} / {{ pages }} 页</span>
                <Button size="sm" variant="secondary" :disabled="page >= pages || loading" @click="goPage(page + 1)">下一页</Button>
            </div>
        </div>
        <Dialog v-model:open="previewOpen">
            <DialogContent class="flex h-[min(760px,calc(100vh-96px))] w-[min(1100px,calc(100vw-48px))] max-w-none flex-col">
                <DialogHeader>
                    <DialogTitle>{{ previewItem.name }}</DialogTitle>
                    <DialogDescription class="text-xs">{{ previewItem.type }} · {{ previewItem.highlight || '实时预览' }}</DialogDescription>
                </DialogHeader>
                <iframe v-if="previewItem.play_url" class="min-h-0 w-full flex-1 rounded-lg border border-border bg-white" :src="previewItem.play_url" title="模板预览" sandbox="allow-scripts allow-same-origin allow-forms allow-popups"></iframe>
                <DialogFooter>
                    <Button size="sm" variant="secondary" @click="previewOpen = false">关闭</Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Search, Star } from 'lucide-vue-next'
import { Button } from '../components/shadcn_ui/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '../components/shadcn_ui/ui/dialog'
import { toast } from '../components/shadcn_ui/lib/useToast'
import { listHtmlTemplates } from '../api/request_data'
defineEmits(['back'])
const PAGE_SIZE = 24
const rows = ref([])
const total = ref(0)
const page = ref(1)
const categories = ref(['全部'])
const category = ref('全部')
const keyword = ref('')
const loading = ref(false)
const favorites = ref(new Set())
const previewOpen = ref(false)
const previewItem = ref({})
const pages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)))
let searchTimer = null
const gradients = ['linear-gradient(135deg, #0ea5e9, #6366f1)', 'linear-gradient(135deg, #f97316, #db2777)', 'linear-gradient(135deg, #22c55e, #0d9488)', 'linear-gradient(135deg, #8b5cf6, #ec4899)', 'linear-gradient(135deg, #06b6d4, #3b82f6)', 'linear-gradient(135deg, #ef4444, #f59e0b)']
const gradientOf = (id) => gradients[Number(id || 0) % gradients.length]
const load = async () => {
    loading.value = true
    try {
        const data = await listHtmlTemplates({ page: page.value, pageSize: PAGE_SIZE, category: category.value === '全部' ? '' : category.value, keyword: keyword.value.trim() })
        rows.value = (data && data.list) || []
        total.value = Number((data && data.total) || 0)
        if (data && Array.isArray(data.categories) && data.categories.length) categories.value = ['全部', ...data.categories]
    } catch (err) {
        rows.value = []
        total.value = 0
        toast.error(`读取模板失败：${err.message}`)
    } finally {
        loading.value = false
    }
}
const selectCategory = (cat) => { category.value = cat; page.value = 1; load() }
const goPage = (next) => { page.value = Math.min(Math.max(1, next), pages.value); load() }
const openPreview = (item) => {
    if (!item.playable || !item.play_url) { toast.info('该模板为工程源码，暂不支持静态预览'); return }
    previewItem.value = item
    previewOpen.value = true
}
const toggleFavorite = (id) => {
    const next = new Set(favorites.value)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    favorites.value = next
}
watch(keyword, () => {
    clearTimeout(searchTimer)
    searchTimer = setTimeout(() => { page.value = 1; load() }, 300)
})
onMounted(load)
onBeforeUnmount(() => clearTimeout(searchTimer))
</script>

<style scoped>
.page-root { display: flex; flex-direction: column; height: 100%; min-width: 0; min-height: 0; overflow: hidden; background: var(--background); }
.page-head { display: flex; flex: none; align-items: center; gap: 12px; padding: 12px 16px; border-bottom: 1px solid var(--border); }
.back-btn { display: inline-flex; align-items: center; gap: 4px; padding: 4px 10px; border: 1px solid var(--border); border-radius: 6px; background: transparent; color: var(--foreground); font-size: 12px; cursor: pointer; }
.back-btn:hover { background: var(--accent); }
.page-title { font-size: 15px; font-weight: 600; }
.page-count { margin-left: auto; color: var(--muted-foreground); font-size: 11px; }
.page-body { flex: 1; min-width: 0; min-height: 0; overflow-x: hidden; overflow-y: auto; padding: 16px; }
.toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; min-width: 0; margin-bottom: 14px; }
.search-wrap { display: flex; align-items: center; gap: 6px; min-width: 200px; max-width: 320px; height: 30px; padding: 0 10px; border: 1px solid var(--border); border-radius: 6px; background: var(--card); color: var(--muted-foreground); }
.search-input { flex: 1; min-width: 0; border: none; background: transparent; color: var(--foreground); font-size: 12px; outline: none; }
.cats { display: flex; flex-wrap: wrap; gap: 6px; min-width: 0; }
.cat-btn { padding: 3px 10px; border: 1px solid var(--border); border-radius: 12px; background: transparent; color: var(--muted-foreground); font-size: 11px; white-space: nowrap; cursor: pointer; }
.cat-btn.on { border-color: var(--primary); color: var(--primary); background: color-mix(in srgb, var(--primary) 10%, transparent); }
.empty { padding: 48px 16px; color: var(--muted-foreground); font-size: 13px; text-align: center; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 12px; min-width: 0; }
.card { min-width: 0; overflow: hidden; border: 1px solid var(--border); border-radius: 10px; background: var(--card); }
.thumb { display: flex; flex-direction: column; justify-content: flex-end; gap: 4px; height: 118px; padding: 10px; color: #fff; position: relative; overflow: hidden; }
.thumb-img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: top center; }
.thumb-tag { position: absolute; top: 8px; right: 8px; padding: 1px 6px; border-radius: 4px; background: rgb(0 0 0 / 0.28); font-size: 10px; }
.thumb-name { font-size: 14px; font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.card-body { display: flex; flex-direction: column; gap: 6px; min-width: 0; padding: 10px 12px 12px; }
.card-head { display: flex; align-items: center; gap: 6px; min-width: 0; }
.card-title { flex: 1; min-width: 0; overflow: hidden; font-size: 13px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.card-title.link { cursor: pointer; }
.card-title.link:hover { color: var(--primary); text-decoration: underline; }
.star-btn { flex: none; padding: 2px; border: none; background: transparent; color: var(--muted-foreground); cursor: pointer; }
.star-btn.on { color: #f59e0b; }
.card-desc { min-height: 34px; color: var(--muted-foreground); font-size: 11px; line-height: 1.6; display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
.card-foot { display: flex; align-items: center; justify-content: space-between; gap: 6px; min-width: 0; color: var(--muted-foreground); font-size: 10px; }
.card-cat { overflow: hidden; padding: 1px 6px; border: 1px solid var(--border); border-radius: 4px; text-overflow: ellipsis; white-space: nowrap; }
.card-count { flex: none; }
.pager { display: flex; align-items: center; justify-content: center; gap: 12px; padding: 18px 0 6px; }
.pager-text { color: var(--muted-foreground); font-size: 12px; }
</style>
