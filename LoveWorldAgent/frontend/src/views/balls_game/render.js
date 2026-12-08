import { WORLD } from './entities'
const BG = '#061015' // 深空底色
const GRID_SMALL = 70 // 细网格
const GRID_LARGE = 280 // 粗网格
const lighten = (hex, amount) => { // 颜色提亮/压暗
    const value = hex.replace('#', '')
    const num = parseInt(value.length === 3 ? value.split('').map((ch) => ch + ch).join('') : value, 16)
    const r = Math.min(255, Math.max(0, (num >> 16) + amount))
    const g = Math.min(255, Math.max(0, ((num >> 8) & 0xff) + amount))
    const b = Math.min(255, Math.max(0, (num & 0xff) + amount))
    return `rgb(${r}, ${g}, ${b})`
}
const boundsOf = (state, width, height) => { // 可视世界范围
    const halfW = width / 2 / state.zoom
    const halfH = height / 2 / state.zoom
    return { left: state.camera.x - halfW, right: state.camera.x + halfW, top: state.camera.y - halfH, bottom: state.camera.y + halfH }
}
function drawWorld(ctx, state, width, height, now) { // 背景、网格与世界边界
    const view = boundsOf(state, width, height)
    const glow = ctx.createRadialGradient(state.camera.x, state.camera.y, 60, state.camera.x, state.camera.y, Math.max(width, height) / state.zoom)
    glow.addColorStop(0, 'rgba(68, 215, 182, 0.075)')
    glow.addColorStop(1, 'rgba(68, 215, 182, 0)')
    ctx.fillStyle = glow
    ctx.fillRect(view.left, view.top, view.right - view.left, view.bottom - view.top)
    ctx.lineWidth = 1 / state.zoom
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.032)'
    for (let x = Math.floor(view.left / GRID_SMALL) * GRID_SMALL; x <= view.right; x += GRID_SMALL) { ctx.beginPath(); ctx.moveTo(x, view.top); ctx.lineTo(x, view.bottom); ctx.stroke() }
    for (let y = Math.floor(view.top / GRID_SMALL) * GRID_SMALL; y <= view.bottom; y += GRID_SMALL) { ctx.beginPath(); ctx.moveTo(view.left, y); ctx.lineTo(view.right, y); ctx.stroke() }
    ctx.strokeStyle = 'rgba(93, 214, 190, 0.075)'
    for (let x = Math.floor(view.left / GRID_LARGE) * GRID_LARGE; x <= view.right; x += GRID_LARGE) { ctx.beginPath(); ctx.moveTo(x, view.top); ctx.lineTo(x, view.bottom); ctx.stroke() }
    for (let y = Math.floor(view.top / GRID_LARGE) * GRID_LARGE; y <= view.bottom; y += GRID_LARGE) { ctx.beginPath(); ctx.moveTo(view.left, y); ctx.lineTo(view.right, y); ctx.stroke() }
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.24)'
    ctx.lineWidth = 8 / state.zoom
    ctx.strokeRect(0, 0, WORLD, WORLD)
    ctx.save()
    ctx.globalAlpha = 0.08 + Math.sin(now / 600) * 0.02
    ctx.strokeStyle = '#ffd166'
    ctx.lineWidth = 2 / state.zoom
    ctx.strokeRect(12, 12, WORLD - 24, WORLD - 24)
    ctx.restore()
}
function drawZone(ctx, state) { // 安全区
    if (state.zone >= WORLD * 0.72) return
    const radius = state.zone / 2
    ctx.save()
    ctx.beginPath()
    ctx.arc(WORLD / 2, WORLD / 2, radius, 0, Math.PI * 2)
    ctx.strokeStyle = `rgba(255, 67, 102, ${0.32 + Math.sin(performance.now() / 500) * 0.12})`
    ctx.lineWidth = 6 / state.zoom
    ctx.setLineDash([26 / state.zoom, 16 / state.zoom])
    ctx.stroke()
    ctx.restore()
}
function drawFoods(ctx, state, view, now) { // 食物
    for (const food of state.foods) {
        if (food.x < view.left - 20 || food.x > view.right + 20 || food.y < view.top - 20 || food.y > view.bottom + 20) continue
        const pulse = 1 + Math.sin(now / 320 + food.phase) * 0.12
        const r = food.radius * pulse
        ctx.save()
        ctx.shadowColor = food.color
        ctx.shadowBlur = 10 / state.zoom
        ctx.fillStyle = food.color
        ctx.beginPath()
        ctx.arc(food.x, food.y, r, 0, Math.PI * 2)
        ctx.fill()
        ctx.restore()
    }
}
function drawViruses(ctx, state, view, now) { // 病毒
    for (const virus of state.viruses) {
        if (virus.x < view.left - 90 || virus.x > view.right + 90 || virus.y < view.top - 90 || virus.y > view.bottom + 90) continue
        const spikes = 18
        ctx.save()
        ctx.translate(virus.x, virus.y)
        ctx.rotate(virus.phase + now / 4200)
        ctx.beginPath()
        for (let index = 0; index < spikes * 2; index += 1) {
            const angle = (Math.PI * index) / spikes
            const radius = index % 2 === 0 ? virus.radius : virus.radius * 0.86
            const x = Math.cos(angle) * radius
            const y = Math.sin(angle) * radius
            if (index === 0) ctx.moveTo(x, y)
            else ctx.lineTo(x, y)
        }
        ctx.closePath()
        const grad = ctx.createRadialGradient(0, 0, virus.radius * 0.2, 0, 0, virus.radius)
        grad.addColorStop(0, '#d8ffe0')
        grad.addColorStop(1, '#3f8f4f')
        ctx.fillStyle = grad
        ctx.shadowColor = '#7dff9a'
        ctx.shadowBlur = 12 / state.zoom
        ctx.fill()
        ctx.restore()
    }
}
function drawSpores(ctx, state) { // 孢子
    for (const spore of state.spores) {
        ctx.save()
        ctx.globalAlpha = Math.max(0, Math.min(1, spore.life))
        ctx.fillStyle = spore.color
        ctx.beginPath()
        ctx.arc(spore.x, spore.y, spore.radius, 0, Math.PI * 2)
        ctx.fill()
        ctx.restore()
    }
}
function drawCell(ctx, group, cell, now, zoom) { // 单个星团细胞
    const r = cell.radius
    ctx.save()
    ctx.shadowColor = group.color
    ctx.shadowBlur = (group.isPlayer ? 20 : 13) / zoom
    const light = lighten(group.color, group.isPlayer ? 56 : 36)
    const grad = ctx.createRadialGradient(cell.x - r * 0.28, cell.y - r * 0.35, r * 0.08, cell.x, cell.y, r)
    grad.addColorStop(0, light)
    grad.addColorStop(0.48, group.color)
    grad.addColorStop(1, lighten(group.color, -42))
    ctx.fillStyle = grad
    ctx.beginPath()
    ctx.arc(cell.x, cell.y, r, 0, Math.PI * 2)
    ctx.fill()
    ctx.shadowBlur = 0
    ctx.lineWidth = (group.isPlayer ? 4 : 2.4) / zoom
    ctx.strokeStyle = group.isPlayer ? 'rgba(255, 255, 255, 0.74)' : 'rgba(255, 255, 255, 0.34)'
    ctx.stroke()
    ctx.globalAlpha = 0.13
    ctx.strokeStyle = '#ffffff'
    ctx.lineWidth = 2 / zoom
    for (let index = 0; index < 3; index += 1) {
        ctx.beginPath()
        ctx.arc(cell.x, cell.y, r * (0.34 + index * 0.16), now / 1600 + index, Math.PI * 1.2 + now / 1600 + index)
        ctx.stroke()
    }
    ctx.globalAlpha = 1
    if (r > 18) {
        ctx.font = `800 ${Math.max(10, Math.min(20, r * 0.42))}px Microsoft YaHei, Segoe UI, sans-serif`
        ctx.textAlign = 'center'
        ctx.textBaseline = 'middle'
        ctx.fillStyle = group.isPlayer ? '#ffffff' : 'rgba(255, 255, 255, 0.92)'
        ctx.fillText(group.name, cell.x, cell.y - 2)
        ctx.font = `700 ${Math.max(9, Math.min(15, r * 0.3))}px Microsoft YaHei, Segoe UI, sans-serif`
        ctx.fillStyle = 'rgba(255, 255, 255, 0.72)'
        ctx.fillText(String(Math.round(cell.mass)), cell.x, cell.y + Math.min(18, r * 0.42))
    }
    ctx.restore()
}
function drawCells(ctx, state, view, now) { // 全部细胞
    const list = []
    for (const group of state.groups) {
        if (group.dead) continue
        for (const cell of group.cells) {
            if (cell.x < view.left - cell.radius - 60 || cell.x > view.right + cell.radius + 60) continue
            if (cell.y < view.top - cell.radius - 60 || cell.y > view.bottom + cell.radius + 60) continue
            list.push({ group, cell })
        }
    }
    list.sort((a, b) => a.cell.radius - b.cell.radius)
    for (const item of list) drawCell(ctx, item.group, item.cell, now, state.zoom)
}
function drawEffects(ctx, state) { // 吞噬粒子
    for (const effect of state.effects) {
        ctx.save()
        ctx.globalAlpha = Math.max(0, effect.life)
        ctx.fillStyle = effect.color
        for (const part of effect.parts) {
            const distance = (1 - effect.life) * part.speed
            ctx.beginPath()
            ctx.arc(effect.x + Math.cos(part.angle) * distance, effect.y + Math.sin(part.angle) * distance, part.size * effect.life, 0, Math.PI * 2)
            ctx.fill()
        }
        ctx.restore()
    }
}
export function drawScene(ctx, state, width, height, now) { // 绘制一帧
    ctx.setTransform(state.dpr, 0, 0, state.dpr, 0, 0)
    ctx.clearRect(0, 0, width, height)
    ctx.fillStyle = BG
    ctx.fillRect(0, 0, width, height)
    const shakeX = state.shake ? (Math.random() - 0.5) * state.shake : 0
    const shakeY = state.shake ? (Math.random() - 0.5) * state.shake : 0
    ctx.save()
    ctx.translate(width / 2 + shakeX, height / 2 + shakeY)
    ctx.scale(state.zoom, state.zoom)
    ctx.translate(-state.camera.x, -state.camera.y)
    const view = boundsOf(state, width, height)
    drawWorld(ctx, state, width, height, now)
    drawZone(ctx, state)
    drawFoods(ctx, state, view, now)
    drawSpores(ctx, state)
    drawViruses(ctx, state, view, now)
    drawCells(ctx, state, view, now)
    drawEffects(ctx, state)
    ctx.restore()
}
export function drawMinimap(ctx, state, size) { // 小地图
    ctx.setTransform(state.dpr || 1, 0, 0, state.dpr || 1, 0, 0)
    ctx.clearRect(0, 0, size, size)
    ctx.fillStyle = 'rgba(8, 18, 24, 0.92)'
    ctx.fillRect(0, 0, size, size)
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.12)'
    ctx.lineWidth = 1
    ctx.strokeRect(0.5, 0.5, size - 1, size - 1)
    const scale = size / WORLD
    if (state.zone < WORLD * 0.72) {
        ctx.beginPath()
        ctx.arc(size / 2, size / 2, (state.zone / 2) * scale, 0, Math.PI * 2)
        ctx.strokeStyle = 'rgba(255, 67, 102, 0.6)'
        ctx.stroke()
    }
    for (const group of state.groups) {
        if (group.dead || !group.cells.length) continue
        const cell = group.cells.reduce((biggest, item) => (item.mass > biggest.mass ? item : biggest), group.cells[0])
        ctx.beginPath()
        ctx.arc(cell.x * scale, cell.y * scale, group.isPlayer ? 3.4 : 2.2, 0, Math.PI * 2)
        ctx.fillStyle = group.color
        ctx.fill()
    }
}
