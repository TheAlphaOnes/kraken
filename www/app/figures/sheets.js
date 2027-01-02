import { HL } from './kernel'
/**
 * Sheets: the files that an agent changed, as a pile of plates with their lines engraved on them. The one at the
 * height of the pointer comes out of the pile to be read, and what lies above it lifts. Lines that are new have a
 * dot. At rest the pile is a little apart, and one sheet sticks out. The slider is how far a sheet comes out.
 */
const { Cam, clamp, disposer, facing, fit, flatDot, mk, place, pointer, prism, proj, put, register, rings, seg } = HL
const { solid, tdone, tset, tval, tween } = HL

const N = 6,
  W = 92,
  D = 74,
  T = 3.2
const REST_Z = [0, 9, 19, 32, 43, 57],
  REST_X = [0, 3, -2, 24, 2, -4]
/** The lines on each sheet: where each begins, where it ends, and whether it is new. */
const TEXT = [
  [
    [0, 40],
    [6, 62],
    [6, 50],
    [12, 44],
    [6, 30],
    [0, 12],
  ],
  [
    [0, 52],
    [0, 34],
    [6, 58],
    [6, 40, 1],
    [6, 46, 1],
    [0, 10],
  ],
  [
    [0, 28],
    [6, 44],
    [12, 60],
    [12, 52],
    [6, 20],
    [0, 36],
  ],
  [
    [0, 46],
    [6, 38],
    [12, 62, 1],
    [12, 48, 1],
    [12, 56, 1],
    [6, 16],
  ],
  [
    [0, 58],
    [6, 30],
    [6, 48],
    [6, 54],
    [0, 22],
    [0, 40],
  ],
  [
    [0, 34],
    [6, 56],
    [6, 42, 1],
    [12, 50],
    [6, 24],
    [0, 14],
  ],
]

function mount({ stage, svg, read }, value) {
  const bag = disposer()
  const C = Cam(45, 0.5, 1.5)
  fit(
    C,
    [
      [-4, 0, 86],
      [W + 56, D, 0],
      [0, D, 0],
      [W + 50, 0, 20],
    ],
    200,
    166,
  )
  const P = proj(C),
    front = facing(C)
  let reach = value,
    act = -1

  const g = mk('g', {}, svg)
  const sheets = TEXT.map((text, i) => {
    const el = solid(g),
      lines = mk('path', { class: 'nf' }, el.g),
      old = mk('path', { class: 'nf lo' }, el.g)
    const dots = text.filter((line) => line[2]).map(() => flatDot(el.g, C, 1.25, 'dot m'))
    return { text, el, lines, old, dots, x: tween(REST_X[i]), z: tween(REST_Z[i]), key: '' }
  })

  function draw(s, x, z) {
    const key = x + ' ' + z
    if (key === s.key) return
    s.key = key
    const [ring, inner] = rings(x, 0, x + W, D, 6, 1.6)
    put(s.el, prism(P, front, ring, inner, z, z + T))
    const at = (a, b, k) => seg(P(x + 16 + a, 12 + k * 10, z + T), P(x + 16 + b, 12 + k * 10, z + T))
    s.lines.setAttribute('d', s.text.map(([a, b, isNew], k) => (isNew ? at(a, b, k) : '')).join(''))
    s.old.setAttribute('d', s.text.map(([a, b, isNew], k) => (isNew ? '' : at(a, b, k))).join(''))
    const fresh = s.text.flatMap((line, k) => (line[2] ? [k] : []))
    s.dots.forEach((dot, k) => place(dot, P(x + 9, 12 + fresh[k] * 10, z + T)))
  }

  const B = register(stage, (_dt, now) => {
    let moves = false
    for (const s of sheets) {
      draw(s, tval(s.x, now), tval(s.z, now))
      if (!tdone(s.x, now) || !tdone(s.z, now)) moves = true
    }
    return moves
  })
  bag.add(B.unregister)

  /** The sheet whose resting near corner is at the height of the pointer. */
  function hit([, y]) {
    const far = REST_Z.map((z) => Math.abs(P(W / 2, D, z)[1] - 8 - y))
    return far.indexOf(Math.min(...far))
  }

  function choose(a, force) {
    if (a === act && !force) return
    const now = performance.now(),
      from = a >= 0 ? a : Math.max(0, act)
    act = a
    sheets.forEach((s, i) => {
      const wait = Math.abs(i - from) * 40
      tset(s.x, a < 0 ? REST_X[i] : i === a ? reach : 0, now, wait)
      tset(s.z, a < 0 ? REST_Z[i] : i * 8 + (i > a ? 24 : 0), now, wait)
      const isChosen = i === (a < 0 ? 3 : a)
      s.el.sil.classList.toggle('hi', isChosen)
      for (const dot of s.dots) dot.classList.toggle('m', !isChosen)
    })
    read.textContent = a < 0 ? 'rest' : `file ${clamp(N - a, 1, N)}`
    B.wake()
  }
  choose(-1, true)

  bag.add(pointer(stage, { move: (p) => choose(hit(p)), leave: () => choose(-1) }))
  bag.add(() => svg.replaceChildren())
  return {
    set: (v) => {
      reach = v
      if (act >= 0) choose(act, true)
    },
    destroy: bag.dispose,
  }
}

export default {
  name: 'sheets',
  means: 'The files an agent changed, in a pile: the one under the pointer comes out to be read.',
  rules: [1, 2, 4, 5],
  range: [26, 42, 54],
  tour: [[200, 120], [200, 170], [200, 215], null],
  mount,
}
