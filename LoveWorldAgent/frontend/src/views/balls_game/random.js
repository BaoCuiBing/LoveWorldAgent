export const clamp = (value, min, max) => Math.min(max, Math.max(min, value)) // 数值夹紧
export const lerp = (from, to, t) => from + (to - from) * t // 线性插值
export const rand = (min, max) => min + Math.random() * (max - min) // 区间随机浮点
export const randInt = (min, max) => Math.floor(rand(min, max + 1)) // 区间随机整数
export const pick = (list) => list[Math.floor(Math.random() * list.length)] // 随机取一项
export const chance = (rate) => Math.random() < rate // 概率命中
export const dist = (a, b) => Math.hypot(a.x - b.x, a.y - b.y) // 两点距离
export const angleOf = (from, to) => Math.atan2(to.y - from.y, to.x - from.x) // 方向角
export const COLORS = ['#44d7b6', '#67e8f9', '#ffd166', '#ff7a90', '#a78bfa', '#f59e0b', '#7dd3fc', '#f472b6', '#34d399'] // 星团配色
export const AI_NAMES = ['星尘旅人', '深空鲸', '脉冲星', '引力井', '赤色彗星', '银河游侠', '暗物质', '光年之外', '星际尘埃'] // 电脑玩家名称
export const randomDirection = () => ({ x: rand(-1, 1), y: rand(-1, 1) }) // 随机方向向量
