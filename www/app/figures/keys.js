import { HL } from './kernel'
/**
 * Keys: a small keyboard. The key under the pointer goes down, its neighbours follow a little, and the read-out says
 * what it does in the app. At rest one is held down. The slider is how deep a key goes.
 */
const { Cam, clamp, disposer, facing, fit, mk, pointer, prism, proj, put, register, rings, seg } = HL
const { solid, spring, stepS, unproj } = HL

const PITCH = 25,
  GAP = 3.5,
  TALL = 15,
  W = 4 * PITCH,
  D = 3 * PITCH
/** Column, row, width in keys, and what it does. */
const KEYS = [
  [0, 0, 1, 'agent'],
  [1, 0, 1, 'graph'],
  [2, 0, 1, 'changes'],
  [3, 0, 1, 'web'],
  [0, 1, 1, 'terminal'],
  [1, 1, 1, 'editor'],
  [2, 1, 1, 'sidebar'],
  [3, 1, 1, 'settings'],
  [0, 2, 1, 'find a file'],
  [1, 2, 2, 'speak'],
  [3, 2, 1, 'open an app'],
]
const HELD = 6

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.9)
  fit(
    C,
    [
      [-6, -6, -9],
      [W + 6, D + 6, -9],
      [W + 6, -6, 0],
      [-6, D + 6, 0],
      [0, 0, TALL],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let deep = value,
    act = -1

  const g = mk('g', {}, svg)
  const [foot, lip] = rings(-7, -7, W + 7 - GAP, D + 7 - GAP, 9, 2)
  put(solid(g), prism(P, front, foot, lip, -9, 0))

  // The nearest to the eye is painted last.
  const keys = KEYS.map(([c, r, wide], i) => ({ c, r, wide, i, z: spring(TALL), drawn: NaN }))
  for (const key of keys.slice().sort((a, b) => a.c + a.r - b.c - b.r)) {
    key.el = solid(g)
    key.bar = mk('path', { class: 'nf lo' }, key.el.g)
    const x = key.c * PITCH,
      y = key.r * PITCH,
      w = key.wide * PITCH - GAP
    key.at = [x + w / 2, y + (PITCH - GAP) / 2]
    ;[key.ring, key.inner] = rings(x, y, x + w, y + PITCH - GAP, 5, 3)
  }

  const B = register(stage, (dt) => {
    let moves = false
    for (const key of keys) {
      if (stepS(key.z, dt)) moves = true
      const z = key.z.x
      if (z === key.drawn) continue
      key.drawn = z
      put(key.el, prism(P, front, key.ring, key.inner, 0, Math.max(1, z)))
      const [x, y] = key.at,
        half = key.wide * 4.5 - 1
      key.bar.setAttribute('d', seg(P(x - half, y, z), P(x + half, y, z)))
    }
    return moves
  })
  bag.add(B.unregister)

  /** The key whose top lies under the pointer, as the keyboard is at rest. */
  function hit([sx, sy]) {
    const [x, y] = unproj(C, sx, sy, TALL)
    if (x < -8 || y < -8 || x > W + 8 || y > D + 8) return -1
    const c = clamp(Math.floor(x / PITCH), 0, 3),
      r = clamp(Math.floor(y / PITCH), 0, 2)
    return KEYS.findIndex(([kc, kr, wide]) => kr === r && c >= kc && c < kc + wide)
  }

  function choose(a, force) {
    if (a === act && !force) return
    act = a
    const on = keys[a < 0 ? HELD : a]
    for (const key of keys) {
      const far = Math.hypot(key.at[0] - on.at[0], key.at[1] - on.at[1]) / PITCH
      key.z.t = key === on ? TALL - deep : a < 0 ? TALL : TALL - clamp(2 - far, 0, 1) * 2.5
      key.el.sil.classList.toggle('hi', key === on)
    }
    read.textContent = a < 0 ? 'rest' : KEYS[a][3]
    B.wake()
  }
  choose(-1, true)

  bag.add(pointer(stage, { move: (p) => choose(hit(p)), leave: () => choose(-1) }))
  bag.add(() => svg.replaceChildren())
  return {
    set: (v) => {
      deep = v
      choose(act, true)
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'keys',
  means: 'A small keyboard: the key under the pointer goes down and says what it does.',
  rules: [1, 2, 5, 8],
  range: [6, 9, 12],
  tour: [[200, 90], [130, 150], [215, 190], null],
  mount,
}
