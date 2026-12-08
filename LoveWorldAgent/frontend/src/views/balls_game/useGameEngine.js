import { onBeforeUnmount, ref } from 'vue'
import { createEffect, createFood, createGroup, createSpore, createVirus, FOOD_TARGET, groupCenter, groupMass, makeGroups, massToRadius, MAX_CELLS, MIN_SPLIT_MASS, EJECT_MASS, respawnGroup, VIRUS_TARGET, WORLD } from './entities'
import { angleOf, chance, clamp, dist, lerp, pick, rand } from './random'
import { drawMinimap, drawScene } from './render'
const ZONE_DELAY = 24 // 安全区开始收缩的秒数
const ZONE_SPEED = 9 // 每秒收缩速度
export function useGameEngine(canvasRef, miniRef) { // 星团大作战引擎：全部行为自动随机
    const running = ref(false)
    const finished = ref(false)
    const stats = ref({ mass: 0, rank: 1, cells: 1, kills: 0 })
    const ranks = ref([])
    const events = ref([])
    const finalMass = ref(0)
    const zone = ref(100) // 安全区剩余百分比
    let state = null // 运行时状态
    let frameId = 0 // 动画帧
    let lastTime = 0 // 上一帧时间
    let hudTime = 0 // HUD 节流
    let eventSeq = 0 // 事件编号
    let observer = null // 画布尺寸监听
    const pushEvent = (text) => { // 追加战况
        eventSeq += 1
        events.value = [{ id: eventSeq, text, time: Date.now() }, ...events.value].slice(0, 5)
    }
    const resize = () => { // 适配容器尺寸与像素比
        const canvas = canvasRef.value
        if (!canvas || !state) return
        const rect = canvas.getBoundingClientRect()
        const dpr = Math.min(2, window.devicePixelRatio || 1)
        state.width = Math.max(240, rect.width)
        state.height = Math.max(240, rect.height)
        state.dpr = dpr
        canvas.width = Math.round(state.width * dpr)
        canvas.height = Math.round(state.height * dpr)
        const mini = miniRef.value
        if (mini) {
            const size = Math.round(mini.getBoundingClientRect().width || 134)
            mini.width = Math.round(size * dpr)
            mini.height = Math.round(size * dpr)
            state.miniSize = size
        }
    }
    const retarget = (group, now) => { // 随机选择新的移动目标
        group.retargetAt = now + rand(1200, 3200)
        if (chance(0.42)) { // 随机漫游
            group.targetX = rand(120, WORLD - 120)
            group.targetY = rand(120, WORLD - 120)
            return
        }
        let best = null // 追猎最近的小细胞
        for (const other of state.groups) {
            if (other === group || other.dead || !other.cells.length) continue
            const target = other.cells[0]
            if (groupMass(other) >= groupMass(group) * 1.1) continue
            const distance = dist(groupCenter(group), target)
            if (!best || distance < best.distance) best = { distance, target }
        }
        if (best && chance(0.7)) { group.targetX = best.target.x; group.targetY = best.target.y; return }
        const food = pick(state.foods) // 追最近食物
        if (food) { group.targetX = food.x; group.targetY = food.y; return }
        group.targetX = rand(120, WORLD - 120)
        group.targetY = rand(120, WORLD - 120)
    }
    const splitGroup = (group, now) => { // 随机分裂
        if (group.cells.length >= MAX_CELLS) return
        const source = group.cells.filter((cell) => cell.mass >= MIN_SPLIT_MASS)
        if (!source.length) return
        const cell = pick(source)
        const angle = Math.atan2(group.targetY - cell.y, group.targetX - cell.x) + rand(-0.3, 0.3)
        const half = cell.mass / 2
        cell.mass = half
        cell.radius = massToRadius(half)
        const target = { x: cell.x + Math.cos(angle) * cell.radius, y: cell.y + Math.sin(angle) * cell.radius }
        const child = { x: target.x, y: target.y, mass: half, radius: massToRadius(half), vx: Math.cos(angle) * 240, vy: Math.sin(angle) * 240, group, splitAt: now + rand(7000, 11000) }
        group.cells.push(child)
        if (group.isPlayer) pushEvent(`你完成了一次分裂，分身 ${group.cells.length} 个`)
    }
    const ejectGroup = (group) => { // 随机吐球
        const cell = group.cells.reduce((biggest, item) => (item.mass > biggest.mass ? item : biggest), group.cells[0])
        if (!cell || cell.mass < 70) return
        cell.mass -= EJECT_MASS
        cell.radius = massToRadius(cell.mass)
        const angle = Math.atan2(group.targetY - cell.y, group.targetX - cell.x) + rand(-0.4, 0.4)
        state.spores.push(createSpore(group, cell, angle))
    }
    const updateGroup = (group, dt, now) => { // 单组自动行为
        if (group.dead) {
            if (now >= group.respawnAt) respawnGroup(group)
            return
        }
        if (!group.cells.length) { group.dead = true; group.respawnAt = now + 4000; return }
        if (now >= group.retargetAt) retarget(group, now)
        const center = groupCenter(group)
        group.x = center.x
        group.y = center.y
        const total = groupMass(group)
        const angle = angleOf(center, { x: group.targetX, y: group.targetY })
        const speed = clamp(300 / (1 + total / 620), 55, 260) * (1 + Math.sin(now / 900 + group.x) * 0.05)
        for (const cell of group.cells) {
            cell.x += Math.cos(angle) * speed * dt + cell.vx * dt
            cell.y += Math.sin(angle) * speed * dt + cell.vy * dt
            cell.vx *= 0.9
            cell.vy *= 0.9
            cell.x = clamp(cell.x, cell.radius, WORLD - cell.radius)
            cell.y = clamp(cell.y, cell.radius, WORLD - cell.radius)
        }
        for (let i = 0; i < group.cells.length; i += 1) { // 同组分离与合并
            for (let j = i + 1; j < group.cells.length; j += 1) {
                const a = group.cells[i]
                const b = group.cells[j]
                const distance = dist(a, b)
                const overlap = a.radius + b.radius - distance
                if (overlap <= 0) continue
                if (now >= a.splitAt && now >= b.splitAt && overlap > Math.min(a.radius, b.radius) * 0.55) {
                    const big = a.mass >= b.mass ? a : b
                    const small = big === a ? b : a
                    big.mass += small.mass
                    big.radius = massToRadius(big.mass)
                    group.cells.splice(group.cells.indexOf(small), 1)
                    if (j >= group.cells.length) break
                    continue
                }
                const angleBetween = angleOf(a, b)
                const push = overlap * 0.5
                a.x -= Math.cos(angleBetween) * push
                a.y -= Math.sin(angleBetween) * push
                b.x += Math.cos(angleBetween) * push
                b.y += Math.sin(angleBetween) * push
            }
        }
        if (chance(dt * 0.18)) splitGroup(group, now) // 随机分裂
        if (chance(dt * 0.35)) ejectGroup(group) // 随机吐球
        for (const cell of group.cells) { // 缓慢衰减
            if (cell.mass > 180) {
                cell.mass -= cell.mass * 0.0025 * dt * 60
                cell.radius = massToRadius(cell.mass)
            }
        }
    }
    const eatFood = (cell, food) => { // 吃掉食物
        cell.mass += food.mass
        cell.radius = massToRadius(cell.mass)
        food.x = rand(20, WORLD - 20)
        food.y = rand(20, WORLD - 20)
        food.color = pick(['#44d7b6', '#67e8f9', '#ffd166', '#ff7a90', '#a78bfa', '#7dd3fc'])
    }
    const updateCollisions = (dt, now) => { // 食物、病毒、细胞互噬
        for (const group of state.groups) {
            if (group.dead) continue
            for (const cell of [...group.cells]) {
                for (const food of state.foods) {
                    if (Math.abs(food.x - cell.x) > cell.radius + 12 || Math.abs(food.y - cell.y) > cell.radius + 12) continue
                    if (dist(cell, food) < cell.radius) eatFood(cell, food)
                }
                for (const virus of state.viruses) {
                    if (cell.radius < virus.radius * 1.05) continue
                    if (dist(cell, virus) > cell.radius - virus.radius * 0.4) continue
                    const pieces = Math.min(4, MAX_CELLS - group.cells.length)
                    for (let index = 0; index < pieces; index += 1) {
                        const part = cell.mass / (pieces + 1)
                        const partAngle = angleOf(virus, cell) + (Math.PI * 2 * index) / Math.max(1, pieces)
                        group.cells.push({ x: cell.x + Math.cos(partAngle) * cell.radius, y: cell.y + Math.sin(partAngle) * cell.radius, mass: part, radius: massToRadius(part), vx: Math.cos(partAngle) * 320, vy: Math.sin(partAngle) * 320, group, splitAt: now + 9000 })
                    }
                    cell.mass = cell.mass / (pieces + 1)
                    cell.radius = massToRadius(cell.mass)
                    state.effects.push(createEffect(virus.x, virus.y, '#7dff9a', 1.4))
                    state.shake = Math.max(state.shake, 3)
                    virus.x = rand(120, WORLD - 120)
                    virus.y = rand(120, WORLD - 120)
                }
            }
        }
        for (let i = 0; i < state.groups.length; i += 1) { // 细胞互噬
            const first = state.groups[i]
            if (first.dead) continue
            for (let j = i + 1; j < state.groups.length; j += 1) {
                const second = state.groups[j]
                if (second.dead) continue
                for (const a of [...first.cells]) {
                    for (const b of [...second.cells]) {
                        if (!first.cells.includes(a) || !second.cells.includes(b)) continue
                        const distance = dist(a, b)
                        const big = a.mass >= b.mass ? a : b
                        const small = big === a ? b : a
                        if (big.mass < small.mass * 1.18) continue
                        if (distance > big.radius - small.radius * 0.35) continue
                        big.mass += small.mass
                        big.radius = massToRadius(big.mass)
                        const owner = a === big ? first : second
                        const victim = owner === first ? second : first
                        owner.kills += 1
                        victim.cells = victim.cells.filter((cell) => cell !== small)
                        state.effects.push(createEffect(big.x, big.y, owner.color, owner.isPlayer ? 1.2 : 1))
                        if (owner.isPlayer) state.shake = Math.max(state.shake, 6)
                        if (!victim.cells.length) {
                            victim.dead = true
                            victim.respawnAt = now + 4200
                            pushEvent(`${owner.name} 淘汰了 ${victim.name}`)
                            if (victim.isPlayer) end()
                        }
                    }
                }
            }
        }
        for (const spore of state.spores) { // 孢子可被吃掉
            for (const group of state.groups) {
                if (group.dead) continue
                for (const cell of group.cells) {
                    if (dist(cell, spore) < cell.radius) {
                        cell.mass += spore.mass
                        cell.radius = massToRadius(cell.mass)
                        spore.life = 0
                        break
                    }
                }
            }
        }
    }
    const updateSpores = (dt) => { // 孢子飞行与消失
        for (const spore of state.spores) {
            spore.x += spore.vx * dt
            spore.y += spore.vy * dt
            spore.vx *= 0.94
            spore.vy *= 0.94
            spore.life -= dt
            spore.x = clamp(spore.x, spore.radius, WORLD - spore.radius)
            spore.y = clamp(spore.y, spore.radius, WORLD - spore.radius)
        }
        state.spores = state.spores.filter((spore) => spore.life > 0)
    }
    const updateEffects = (dt) => { // 粒子寿命
        for (const effect of state.effects) effect.life -= dt * 1.6
        state.effects = state.effects.filter((effect) => effect.life > 0)
    }
    const updateZone = (dt) => { // 安全区收缩与区外伤害
        if (state.elapsed > ZONE_DELAY) state.zone = Math.max(WORLD * 0.34, state.zone - ZONE_SPEED * dt)
        if (state.zone >= WORLD * 0.72) return
        const radius = state.zone / 2
        const now = state.elapsed * 1000
        for (const group of state.groups) {
            if (group.dead) continue
            for (const cell of [...group.cells]) {
                if (dist(cell, { x: WORLD / 2, y: WORLD / 2 }) < radius) continue
                cell.mass -= cell.mass * 0.12 * dt
                cell.radius = massToRadius(cell.mass)
                if (cell.mass < 18) {
                    group.cells = group.cells.filter((item) => item !== cell)
                    if (!group.cells.length) {
                        group.dead = true
                        group.respawnAt = now + 5000
                        if (group.isPlayer) end()
                    }
                }
            }
        }
    }
    const updateCamera = (dt) => { // 跟随玩家
        const player = state.groups.find((group) => group.isPlayer)
        const center = player && player.cells.length ? groupCenter(player) : state.camera
        const mass = player ? groupMass(player) : 0
        const targetZoom = clamp(1.02 - mass / 8000, 0.48, 1.02)
        state.camera.x = lerp(state.camera.x, center.x, Math.min(1, dt * 7))
        state.camera.y = lerp(state.camera.y, center.y, Math.min(1, dt * 7))
        state.zoom = lerp(state.zoom, targetZoom, Math.min(1, dt * 2.4))
    }
    const refreshHud = () => { // 节流刷新面板
        const alive = state.groups.filter((group) => !group.dead && group.cells.length)
        const sorted = [...alive].sort((a, b) => groupMass(b) - groupMass(a))
        const player = state.groups.find((group) => group.isPlayer)
        const mass = player ? Math.round(groupMass(player)) : 0
        stats.value = { mass, rank: Math.max(1, sorted.findIndex((group) => group.isPlayer) + 1), cells: player ? player.cells.length : 0, kills: player ? player.kills : 0 }
        zone.value = Math.round((state.zone / WORLD) * 100)
        ranks.value = sorted.slice(0, 6).map((group, index) => ({ id: `${group.name}-${index}`, name: group.name, mass: Math.round(groupMass(group)), color: group.color, isPlayer: group.isPlayer }))
    }
    const loop = (time) => { // 主循环
        if (!state || !state.running) return
        const now = time || performance.now()
        const dt = Math.min(0.05, (now - (lastTime || now)) / 1000)
        lastTime = now
        state.elapsed += dt
        for (const group of state.groups) updateGroup(group, dt, state.elapsed * 1000)
        updateCollisions(dt, state.elapsed * 1000)
        updateSpores(dt)
        updateEffects(dt)
        updateZone(dt)
        updateCamera(dt)
        state.shake = Math.max(0, state.shake - dt * 40)
        const canvas = canvasRef.value
        if (canvas && canvas.getContext) drawScene(canvas.getContext('2d'), state, state.width, state.height, now)
        const mini = miniRef.value
        if (mini && mini.getContext) drawMinimap(mini.getContext('2d'), state, state.miniSize || 134)
        if (now - hudTime > 120) { refreshHud(); hudTime = now }
        frameId = requestAnimationFrame(loop)
    }
    const start = () => { // 开始游戏
        const canvas = canvasRef.value
        if (!canvas) return
        state = {
            running: true, groups: makeGroups(9), foods: [], viruses: [], spores: [], effects: [],
            camera: { x: WORLD / 2, y: WORLD / 2 }, zoom: 1, elapsed: 0, zone: WORLD, shake: 0,
            width: 800, height: 600, dpr: 1, miniSize: 134,
        }
        for (let index = 0; index < FOOD_TARGET; index += 1) state.foods.push(createFood())
        for (let index = 0; index < VIRUS_TARGET; index += 1) state.viruses.push(createVirus())
        const player = state.groups.find((group) => group.isPlayer)
        state.camera.x = player.x
        state.camera.y = player.y
        running.value = true
        finished.value = false
        finalMass.value = 0
        events.value = []
        pushEvent('星团大作战开始，所有星团已自动行动')
        resize()
        if (!observer) {
            observer = new ResizeObserver(() => resize())
            if (canvas.parentElement) observer.observe(canvas.parentElement)
        }
        lastTime = 0
        frameId = requestAnimationFrame(loop)
    }
    const end = () => { // 结束游戏并结算
        if (!state || !state.running) return
        state.running = false
        const player = state.groups.find((group) => group.isPlayer)
        finalMass.value = player ? Math.round(groupMass(player)) : 0
        running.value = false
        finished.value = true
        cancelAnimationFrame(frameId)
        pushEvent(`本轮结束，最终质量 ${finalMass.value}`)
        refreshHud()
    }
    const destroy = () => { // 释放资源
        cancelAnimationFrame(frameId)
        if (observer) { observer.disconnect(); observer = null }
        if (state) state.running = false
    }
    onBeforeUnmount(destroy)
    return { running, finished, stats, ranks, events, finalMass, zone, start, end, destroy }
}
