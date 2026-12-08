import { AI_NAMES, COLORS, chance, pick, rand, randInt } from './random'
export const WORLD = 4200 // 世界边长
export const FOOD_TARGET = 900 // 食物目标数量
export const VIRUS_TARGET = 22 // 病毒目标数量
export const MAX_CELLS = 8 // 单组最大分身数
export const START_MASS = 120 // 初始质量
export const MIN_SPLIT_MASS = 70 // 可分裂最小质量
export const EJECT_MASS = 14 // 单次吐球质量
export const massToRadius = (mass) => Math.sqrt(Math.max(1, mass)) * 4.2 // 质量转半径
export const groupMass = (group) => group.cells.reduce((sum, cell) => sum + cell.mass, 0) // 组总质量
export const groupCenter = (group) => { // 组重心
    if (!group.cells.length) return { x: group.x, y: group.y }
    let x = 0
    let y = 0
    let total = 0
    for (const cell of group.cells) { x += cell.x * cell.mass; y += cell.y * cell.mass; total += cell.mass }
    return { x: x / total, y: y / total }
}
export const createCell = (group, x, y, mass) => ({ x, y, mass, radius: massToRadius(mass), vx: 0, vy: 0, group, splitAt: 0 }) // 创建单个细胞
export const createGroup = ({ name, color, isPlayer = false, x = rand(400, WORLD - 400), y = rand(400, WORLD - 400) }) => { // 创建一个星团
    const group = { name, color, isPlayer, cells: [], x, y, targetX: x, targetY: y, retargetAt: 0, splitAt: 0, ejectAt: 0, dead: false, respawnAt: 0, kills: 0 }
    group.cells.push(createCell(group, x, y, isPlayer ? START_MASS : rand(60, 220)))
    return group
}
export const createFood = () => ({ // 随机食物
    x: rand(20, WORLD - 20), y: rand(20, WORLD - 20),
    radius: rand(4.5, 8.5), mass: rand(6, 16),
    color: pick(COLORS), phase: rand(0, Math.PI * 2), speed: rand(0.4, 1.4),
})
export const createVirus = () => ({ // 随机病毒（可被大细胞撞裂）
    x: rand(120, WORLD - 120), y: rand(120, WORLD - 120),
    radius: rand(42, 62), phase: rand(0, Math.PI * 2), rotate: rand(-0.5, 0.5),
})
export const createSpore = (group, cell, angle) => ({ // 吐出的孢子
    x: cell.x + Math.cos(angle) * (cell.radius + 6), y: cell.y + Math.sin(angle) * (cell.radius + 6),
    vx: Math.cos(angle) * 620, vy: Math.sin(angle) * 620,
    mass: EJECT_MASS, radius: massToRadius(EJECT_MASS), color: group.color, life: 1.8, group,
})
export const createEffect = (x, y, color, power = 1) => ({ // 吞噬粒子特效
    x, y, color, life: 1, power,
    parts: Array.from({ length: randInt(5, 10) }, () => ({ angle: rand(0, Math.PI * 2), speed: rand(40, 190) * power, size: rand(1.5, 4) })),
})
export const respawnGroup = (group) => { // 复活一个电脑星团
    group.dead = false
    group.cells = []
    group.x = rand(300, WORLD - 300)
    group.y = rand(300, WORLD - 300)
    group.cells.push(createCell(group, group.x, group.y, rand(60, 150)))
    group.targetX = group.x
    group.targetY = group.y
    group.respawnAt = 0
}
export const makeGroups = (count = 9) => { // 玩家 + 电脑星团
    const groups = [createGroup({ name: '你', color: COLORS[0], isPlayer: true })]
    const colors = COLORS.slice(1)
    for (let index = 0; index < count; index += 1) {
        groups.push(createGroup({ name: AI_NAMES[index % AI_NAMES.length], color: colors[index % colors.length] }))
    }
    return groups
}
export const randomName = () => `${pick(AI_NAMES)}${chance(0.35) ? randInt(2, 99) : ''}` // 随机昵称
