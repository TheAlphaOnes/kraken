<script setup lang="ts">
import { inject, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { themeRevision } from "../../../lib/theme";
import { appZoom } from "../../../lib/app-zoom";
import { PAGE_SHOWN } from "../../../lib/page-shown";
import { isMotionOff } from "../../../ui/motion";

/** A round button face of liquid metal, drawn by a WebGL shader. */
const { running = true } = defineProps<{ running?: boolean }>();

const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const ready = shallowRef(false);
/** A hidden space of the right sidebar is kept alive, and draws nothing. */
const pageShown = inject(PAGE_SHOWN, null);
/** The metal flows slowly, so more frames only cost power. */
const FRAME_TIME = 1000 / 30;

const VERTEX = `
attribute vec2 aPos;
void main() {
  gl_Position = vec4(aPos, 0.0, 1.0);
}
`;

const FRAGMENT = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

uniform vec2 uRes;
uniform float uTime;
uniform vec3 uAccent;
uniform float uHover;
uniform vec2 uPointer;

float hash(vec2 p) {
  p = fract(p * vec2(127.1, 311.7));
  p += dot(p, p + 34.23);
  return fract(p.x * p.y);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
    mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
    u.y
  );
}

float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  mat2 m = mat2(1.6, 1.2, -1.2, 1.6);
  for (int i = 0; i < 3; i++) {
    v += a * noise(p);
    p = m * p + vec2(13.7, 7.1);
    a *= 0.45;
  }
  return v;
}

// Height of a slow, swirling liquid surface.
float liquid(vec2 p, float t) {
  vec2 q = vec2(
    fbm(p + vec2(0.0, 0.30 * t)),
    fbm(p + vec2(5.2, 1.3) - vec2(0.35 * t, 0.0))
  );
  vec2 r = vec2(
    fbm(p + 1.4 * q + vec2(1.7, 9.2) + vec2(0.18 * t, 0.10 * t)),
    fbm(p + 1.4 * q + vec2(8.3, 2.8) - vec2(0.22 * t, 0.12 * t))
  );
  return fbm(p + 1.6 * r);
}

// A chrome studio: sky above, a dark window band, bright strips, and the
// theme accent glowing up from below.
vec3 studio(vec3 d) {
  float y = d.y;
  vec3 col = mix(vec3(0.36, 0.39, 0.46), vec3(0.70, 0.74, 0.81), smoothstep(-0.7, 0.25, y));
  col = mix(col, vec3(1.0), smoothstep(0.34, 0.90, y));
  float dark = smoothstep(0.10, 0.0, abs(y - 0.28));
  col = mix(col, vec3(0.12, 0.13, 0.16), dark * 0.8);
  float strip = smoothstep(0.055, 0.0, abs(y - 0.02));
  col = mix(col, vec3(1.0), strip * 0.9);
  float strip2 = smoothstep(0.035, 0.0, abs(y + 0.30));
  col = mix(col, vec3(0.98), strip2 * 0.65);
  float glow = smoothstep(0.34, 0.0, abs(y + 0.58));
  col = mix(col, mix(vec3(1.0), uAccent, 0.7), glow * (0.45 + 0.25 * uHover));
  return col;
}

void main() {
  vec2 uv = (gl_FragCoord.xy - 0.5 * uRes) / (0.5 * min(uRes.x, uRes.y));
  float r = length(uv);
  float edge = 2.0 / min(uRes.x, uRes.y);
  float alpha = 1.0 - smoothstep(1.0 - 1.5 * edge, 1.0, r);
  if (alpha <= 0.0) {
    gl_FragColor = vec4(0.0);
    return;
  }

  vec2 flow = uv * 1.05 + uPointer * 0.10 * uHover;

  // Dome normal of the button face.
  vec3 n = normalize(vec3(uv, sqrt(max(0.0, 1.0 - r * r))));

  // Liquid ripple bends the normals, so the reflections flow.
  float e = 0.06;
  float h0 = liquid(flow, uTime);
  float hx = liquid(flow + vec2(e, 0.0), uTime);
  float hy = liquid(flow + vec2(0.0, e), uTime);
  vec2 grad = vec2(hx - h0, hy - h0) / e;
  n = normalize(n + vec3(grad * 0.2, 0.0));

  vec3 view = vec3(0.0, 0.0, 1.0);
  vec3 col = studio(reflect(-view, n));

  // Key light, nudged by the pointer when hovering.
  vec3 light = normalize(vec3(-0.42 + uPointer.x * 0.25 * uHover, 0.55 + uPointer.y * 0.25 * uHover, 0.72));
  vec3 halfDir = normalize(light + view);
  float spec = pow(max(dot(n, halfDir), 0.0), 42.0);
  col += vec3(spec * 0.85);

  // Fresnel rim picks up the theme accent.
  float fres = pow(1.0 - max(dot(n, view), 0.0), 2.5);
  col = mix(col, mix(uAccent, vec3(1.0), 0.25), fres * 0.5);

  // Depth at the edge.
  col *= 1.0 - 0.32 * smoothstep(0.72, 1.0, r);

  gl_FragColor = vec4(clamp(col, 0.0, 1.0) * alpha, alpha);
}
`;

let gl: WebGLRenderingContext | null = null;
let program: WebGLProgram | null = null;
const uniforms: Record<string, WebGLUniformLocation | null> = {};
let raf = 0;
let last = 0;
let time = 0;
let width = 0;
let height = 0;
let hover = 0;
let hoverTarget = 0;
const pointer = [0, 0];
const pointerTarget = [0, 0];
let accent: [number, number, number] = [0.83, 0.12, 0.42];
let resizeObserver: ResizeObserver | null = null;
let motionObserver: MutationObserver | null = null;
let reducedMotion: MediaQueryList | null = null;
let host: HTMLElement | null = null;

function parseColor(raw: string): [number, number, number] | null {
  const value = raw.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value);
  if (hex) {
    const h = hex[1].length === 3 ? hex[1].replace(/(.)/g, "$1$1") : hex[1];
    const n = Number.parseInt(h, 16);
    return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
  }
  const rgb = /^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i.exec(value);
  if (rgb) return [Number(rgb[1]) / 255, Number(rgb[2]) / 255, Number(rgb[3]) / 255];
  return null;
}

function readAccent() {
  const style = getComputedStyle(document.documentElement);
  const parsed = parseColor(style.getPropertyValue("--accent"));
  if (parsed) accent = parsed;
}

function shader(type: number, source: string): WebGLShader | null {
  if (!gl) return null;
  const s = gl.createShader(type);
  if (!s) return null;
  gl.shaderSource(s, source);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    gl.deleteShader(s);
    return null;
  }
  return s;
}

function init(): boolean {
  const el = canvas.value;
  if (!el) return false;
  gl = el.getContext("webgl", { alpha: true, antialias: false, premultipliedAlpha: true });
  if (!gl) return false;
  const vs = shader(gl.VERTEX_SHADER, VERTEX);
  const fs = shader(gl.FRAGMENT_SHADER, FRAGMENT);
  if (!vs || !fs) return false;
  const p = gl.createProgram();
  if (!p) return false;
  gl.attachShader(p, vs);
  gl.attachShader(p, fs);
  gl.linkProgram(p);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return false;
  program = p;
  gl.useProgram(program);

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const aPos = gl.getAttribLocation(program, "aPos");
  gl.enableVertexAttribArray(aPos);
  gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);

  for (const name of ["uRes", "uTime", "uAccent", "uHover", "uPointer"]) {
    uniforms[name] = gl.getUniformLocation(program, name);
  }
  gl.disable(gl.DEPTH_TEST);
  gl.disable(gl.BLEND);
  return true;
}

function resize() {
  const el = canvas.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) return;
  const scale = (window.devicePixelRatio || 1) * Math.max(1, appZoom);
  const w = Math.max(8, Math.min(192, Math.round(rect.width * scale)));
  const h = Math.max(8, Math.min(192, Math.round(rect.height * scale)));
  if (w === width && h === height) return;
  width = w;
  height = h;
  el.width = w;
  el.height = h;
}

function draw() {
  if (!gl || !program || width < 1 || height < 1) return;
  gl.viewport(0, 0, width, height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.uniform2f(uniforms.uRes ?? null, width, height);
  gl.uniform1f(uniforms.uTime ?? null, time);
  gl.uniform3f(uniforms.uAccent ?? null, accent[0], accent[1], accent[2]);
  gl.uniform1f(uniforms.uHover ?? null, hover);
  gl.uniform2f(uniforms.uPointer ?? null, pointer[0], pointer[1]);
  gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
}

function animates(): boolean {
  return ready.value && running && (pageShown?.value ?? true) && !isMotionOff();
}

function step(now: number) {
  raf = 0;
  if (!animates()) {
    draw();
    return;
  }
  raf = requestAnimationFrame(step);
  // A frame can come a little early.
  if (now - last < FRAME_TIME - 4) return;
  const dt = Math.min(0.05, Math.max(0, (now - last) / 1000));
  last = now;
  time += dt;
  const k = Math.min(1, dt * 10);
  hover += (hoverTarget - hover) * k;
  pointer[0] += (pointerTarget[0] - pointer[0]) * k;
  pointer[1] += (pointerTarget[1] - pointer[1]) * k;
  draw();
}

function sync() {
  cancelAnimationFrame(raf);
  raf = 0;
  if (animates()) {
    last = performance.now();
    raf = requestAnimationFrame(step);
  } else {
    draw();
  }
}

/** Without movement there is no frame that goes there. */
function settle() {
  if (raf) return;
  hover = hoverTarget;
  pointer[0] = pointerTarget[0];
  pointer[1] = pointerTarget[1];
  draw();
}

function onEnter() {
  hoverTarget = 1;
  settle();
}

function onLeave() {
  hoverTarget = 0;
  pointerTarget[0] = 0;
  pointerTarget[1] = 0;
  settle();
}

function onMove(event: PointerEvent) {
  const el = canvas.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) return;
  pointerTarget[0] = ((event.clientX - rect.left) / rect.width) * 2 - 1;
  pointerTarget[1] = 1 - ((event.clientY - rect.top) / rect.height) * 2;
}

/** The engine takes the context away when there are too many, or after a sleep. The style below shows then. */
function onLost(event: Event) {
  event.preventDefault(); // Else it never comes back.
  ready.value = false;
  sync();
}

function onRestored() {
  ready.value = init();
  sync();
}

onMounted(() => {
  if (!init()) return;
  readAccent();
  ready.value = true;
  resize();
  draw();
  canvas.value?.addEventListener("webglcontextlost", onLost);
  canvas.value?.addEventListener("webglcontextrestored", onRestored);

  const el = canvas.value;
  if (el) {
    host = el.closest("button") ?? el;
    host.addEventListener("pointerenter", onEnter);
    host.addEventListener("pointerleave", onLeave);
    host.addEventListener("pointermove", onMove);
    resizeObserver = new ResizeObserver(() => {
      resize();
      if (!raf) draw();
    });
    resizeObserver.observe(el);
  }

  motionObserver = new MutationObserver(sync);
  motionObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-motion"] });
  reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  reducedMotion.addEventListener("change", sync);
  sync();
});

watch(() => [running, pageShown?.value], sync);

watch(themeRevision, () => {
  readAccent();
  if (!raf) draw();
});

onBeforeUnmount(() => {
  cancelAnimationFrame(raf);
  raf = 0;
  canvas.value?.removeEventListener("webglcontextlost", onLost);
  canvas.value?.removeEventListener("webglcontextrestored", onRestored);
  resizeObserver?.disconnect();
  motionObserver?.disconnect();
  reducedMotion?.removeEventListener("change", sync);
  if (host) {
    host.removeEventListener("pointerenter", onEnter);
    host.removeEventListener("pointerleave", onLeave);
    host.removeEventListener("pointermove", onMove);
  }
  gl?.getExtension("WEBGL_lose_context")?.loseContext();
  gl = null;
  program = null;
  ready.value = false;
});
</script>

<template>
  <canvas ref="canvas" v-show="ready" class="metal" aria-hidden="true" />
</template>

<style scoped>
.metal {
  position: absolute;
  inset: 0;
  z-index: -1;
  display: block;
  width: 100%;
  height: 100%;
  border-radius: 50%;
  pointer-events: none;
}
</style>
