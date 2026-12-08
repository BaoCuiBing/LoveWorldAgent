<template>
    <div class="page-root">
        <header class="page-head">
            <button class="back-btn" type="button" @click="$emit('back')">
                <ArrowLeft :size="15" />
                <span>返回</span>
            </button>
            <div class="page-title">我的站点</div>
        </header>
        <div class="page-body">
            <div class="toolbar">
                <div class="search-wrap">
                    <Search :size="14" />
                    <input v-model="keyword" class="search-input" placeholder="搜索站点名称" />
                </div>
                <select v-model="status" class="status-select">
                    <option value="all">全部状态</option>
                    <option value="running">运行中</option>
                    <option value="stopped">已停止</option>
                </select>
                <button class="deploy-btn" type="button" @click="onDeploy">
                    <Plus :size="14" />
                    <span>新建部署</span>
                </button>
            </div>
            <div class="empty">
                <div class="empty-icon"><Globe :size="28" /></div>
                <div class="empty-title">限时免费</div>
                <div class="empty-desc">还没有站点。新建部署后，可在这里查看运行状态、域名与访问入口。</div>
                <button class="empty-btn" type="button" @click="onDeploy">新建部署</button>
            </div>
        </div>
    </div>
</template>

<script setup>
import { ref } from 'vue'
import { ArrowLeft, Globe, Plus, Search } from 'lucide-vue-next'
import { toast } from '../../components/shadcn_ui/lib/useToast'
defineEmits(['back'])
const keyword = ref('')
const status = ref('all')
const onDeploy = () => toast.info('新建部署功能即将开放')
</script>

<style scoped>
.page-root { display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--background); }
.page-head { display: flex; align-items: center; gap: 12px; padding: 12px 16px; border-bottom: 1px solid var(--border); }
.back-btn { display: inline-flex; align-items: center; gap: 4px; padding: 4px 10px; border: 1px solid var(--border); border-radius: 6px; background: transparent; color: var(--foreground); font-size: 12px; cursor: pointer; }
.back-btn:hover { background: var(--accent); }
.page-title { font-size: 15px; font-weight: 600; }
.page-body { flex: 1; min-height: 0; overflow-y: auto; padding: 16px; }
.toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 16px; }
.search-wrap { display: flex; align-items: center; gap: 6px; flex: 1; min-width: 220px; height: 30px; padding: 0 10px; border: 1px solid var(--border); border-radius: 6px; background: var(--card); color: var(--muted-foreground); }
.search-input { flex: 1; min-width: 0; border: none; background: transparent; color: var(--foreground); font-size: 12px; outline: none; }
.status-select { height: 30px; padding: 0 8px; border: 1px solid var(--border); border-radius: 6px; background: var(--card); color: var(--foreground); font-size: 12px; }
.deploy-btn, .empty-btn { display: inline-flex; align-items: center; gap: 4px; padding: 5px 12px; border: 1px solid var(--primary); border-radius: 6px; background: var(--primary); color: var(--primary-foreground); font-size: 12px; cursor: pointer; }
.empty { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 64px 16px; border: 1px dashed var(--border); border-radius: 12px; text-align: center; }
.empty-icon { display: inline-flex; align-items: center; justify-content: center; width: 56px; height: 56px; border-radius: 14px; background: var(--muted); color: var(--primary); }
.empty-title { font-size: 16px; font-weight: 700; }
.empty-desc { max-width: 420px; color: var(--muted-foreground); font-size: 12px; line-height: 1.7; }
.empty-btn { margin-top: 6px; }
</style>