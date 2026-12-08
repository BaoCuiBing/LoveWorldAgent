<template>
    <div class="game-page">
        <header class="game-head">
            <button class="back-btn" type="button" @click="$emit('back')">
                <ArrowLeft :size="15" />
                <span>返回</span>
            </button>
            <div class="game-title">World 随机游 · 星团大作战</div>
            <div class="game-actions">
                <Button v-if="!running" size="sm" @click="start">
                    <Play :size="13" />
                    <span>开始游戏</span>
                </Button>
                <Button v-else size="sm" variant="destructive" @click="end">
                    <Square :size="13" />
                    <span>结束游戏</span>
                </Button>
            </div>
        </header>
        <div class="game-stage">
            <canvas ref="canvasRef" class="game-canvas"></canvas>
            <div class="hud hud-stats">
                <Card class="hud-card">
                    <CardHeader class="hud-card-head">
                        <CardTitle class="hud-card-title">星团大作战</CardTitle>
                        <Badge :variant="running ? 'default' : 'secondary'">{{ running ? '运行中' : '待开始' }}</Badge>
                    </CardHeader>
                    <CardContent class="stats">
                        <div class="stat"><span class="label">质量</span><span class="value">{{ stats.mass }}</span></div>
                        <div class="stat"><span class="label">排名</span><span class="value">{{ stats.rank }}</span></div>
                        <div class="stat"><span class="label">分身</span><span class="value">{{ stats.cells }}</span></div>
                        <div class="stat"><span class="label">淘汰</span><span class="value">{{ stats.kills }}</span></div>
                    </CardContent>
                    <div class="zone-row">
                        <span class="zone-label">安全区</span>
                        <Progress :model-value="zone" class="zone-bar" />
                        <span class="zone-value">{{ zone }}%</span>
                    </div>
                </Card>
            </div>
            <div class="hud hud-rank">
                <Card class="hud-card">
                    <CardHeader class="hud-card-head"><CardTitle class="hud-card-title">排行榜</CardTitle></CardHeader>
                    <CardContent class="rank-list">
                        <div v-for="(row, index) in ranks" :key="row.id" class="rank-row" :class="{ me: row.isPlayer }">
                            <span class="rank-index">{{ index + 1 }}</span>
                            <span class="rank-dot" :style="{ background: row.color }"></span>
                            <span class="rank-name">{{ row.name }}</span>
                            <span class="rank-mass">{{ row.mass }}</span>
                        </div>
                        <div v-if="!ranks.length" class="rank-empty">等待开始</div>
                    </CardContent>
                </Card>
            </div>
            <div class="hud hud-events">
                <Card class="hud-card events-card">
                    <CardHeader class="hud-card-head"><CardTitle class="hud-card-title">战况</CardTitle></CardHeader>
                    <CardContent class="event-list">
                        <div v-for="item in events" :key="item.id" class="event-row">{{ item.text }}</div>
                        <div v-if="!events.length" class="event-row muted">暂无战况</div>
                    </CardContent>
                </Card>
                <Card class="hud-card map-card">
                    <canvas ref="miniRef" class="minimap"></canvas>
                </Card>
            </div>
            <div v-if="!running" class="game-mask">
                <div class="mask-title">{{ finished ? '本轮结束' : '星团大作战' }}</div>
                <div class="mask-mass">{{ finished ? `最终质量 ${finalMass}` : '点击右上角开始游戏' }}</div>
                <div class="mask-desc">所有星团自动移动、分裂、吐球与互噬，你只需开始或结束。</div>
            </div>
        </div>
    </div>
</template>

<script setup>
import { ArrowLeft, Play, Square } from 'lucide-vue-next'
import { ref } from 'vue'
import { Badge } from '@/components/shadcn_ui/ui/badge'
import { Button } from '@/components/shadcn_ui/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/shadcn_ui/ui/card'
import { Progress } from '@/components/shadcn_ui/ui/progress'
import { useGameEngine } from './useGameEngine'
defineEmits(['back'])
const canvasRef = ref(null)
const miniRef = ref(null)
const { running, finished, stats, ranks, events, finalMass, zone, start, end } = useGameEngine(canvasRef, miniRef)
</script>

<style scoped>
.game-page { display: flex; flex-direction: column; height: 100%; min-width: 0; min-height: 0; overflow: hidden; background: #061015; }
.game-head { display: flex; flex: none; align-items: center; gap: 12px; padding: 10px 16px; border-bottom: 1px solid rgb(255 255 255 / 0.08); }
.back-btn { display: inline-flex; align-items: center; gap: 4px; padding: 4px 10px; border: 1px solid rgb(255 255 255 / 0.16); border-radius: 6px; background: transparent; color: #e6f6f2; font-size: 12px; cursor: pointer; }
.back-btn:hover { background: rgb(255 255 255 / 0.08); }
.game-title { font-size: 14px; font-weight: 600; color: #e6f6f2; letter-spacing: 0.4px; }
.game-actions { display: flex; gap: 8px; margin-left: auto; }
.game-stage { position: relative; flex: 1; min-width: 0; min-height: 0; overflow: hidden; }
.game-canvas { display: block; width: 100%; height: 100%; }
.hud { position: absolute; z-index: 2; pointer-events: none; }
.hud-stats { top: 12px; left: 12px; }
.hud-rank { top: 12px; right: 12px; }
.hud-events { bottom: 12px; left: 12px; display: flex; align-items: flex-end; gap: 10px; }
.hud-card { min-width: 0; border-color: rgb(255 255 255 / 0.1); background: rgb(8 18 24 / 0.82); backdrop-filter: blur(6px); }
.hud-card-head { display: flex; flex-direction: row; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 10px 0; }
.hud-card-title { font-size: 12px; font-weight: 600; color: #cdeee6; }
.stats { display: grid; grid-template-columns: repeat(4, minmax(48px, auto)); gap: 12px; padding: 8px 10px 6px; }
.stat { display: flex; flex-direction: column; gap: 2px; }
.label { color: rgb(174 214 205 / 0.72); font-size: 10px; }
.value { color: #ffffff; font-size: 16px; font-weight: 700; line-height: 1.1; }
.zone-row { display: flex; align-items: center; gap: 8px; padding: 0 10px 10px; }
.zone-label, .zone-value { flex: none; color: rgb(174 214 205 / 0.72); font-size: 10px; }
.zone-bar { height: 4px; }
.rank-list { display: flex; flex-direction: column; gap: 3px; min-width: 168px; padding: 6px 10px 10px; }
.rank-row { display: flex; align-items: center; gap: 6px; color: #d7e9e4; font-size: 11px; }
.rank-row.me { color: #44d7b6; font-weight: 700; }
.rank-index { flex: none; width: 12px; color: rgb(174 214 205 / 0.6); text-align: right; }
.rank-dot { flex: none; width: 7px; height: 7px; border-radius: 50%; }
.rank-name { flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.rank-mass { flex: none; color: rgb(255 255 255 / 0.86); font-variant-numeric: tabular-nums; }
.rank-empty { padding: 8px 0; color: rgb(174 214 205 / 0.6); font-size: 11px; }
.event-list { display: flex; flex-direction: column; gap: 2px; width: 232px; padding: 6px 10px 10px; }
.event-row { overflow: hidden; color: #d7e9e4; font-size: 11px; white-space: nowrap; text-overflow: ellipsis; }
.event-row.muted { color: rgb(174 214 205 / 0.6); }
.map-card { padding: 6px; }
.minimap { display: block; width: 134px; height: 134px; border-radius: 6px; }
.game-mask { position: absolute; z-index: 3; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; background: radial-gradient(circle at 50% 42%, rgb(68 215 182 / 0.12), transparent 62%), rgb(6 16 21 / 0.72); }
.mask-title { color: #eafaf6; font-size: 26px; font-weight: 800; letter-spacing: 2px; }
.mask-mass { color: #44d7b6; font-size: 15px; font-weight: 600; }
.mask-desc { max-width: 420px; padding: 0 24px; color: rgb(174 214 205 / 0.78); font-size: 12px; line-height: 1.8; text-align: center; }
@media (max-width: 900px) {
    .event-list { width: 160px; }
    .map-card { display: none; }
}
</style>
