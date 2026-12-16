// A monitor floats in space and the page is told around it. Its screen runs the bundled
// shader wallpapers with WebGPU, wrapped exactly the way crates/piko-render wraps them, and
// scrolling moves the set from one scene to the next.

// ---------------------------------------------------------------------------------------
// Shaders
// ---------------------------------------------------------------------------------------

// Kept in step with SHADER_PRELUDE and SHADER_POSTLUDE in crates/piko-render/src/shader_content.rs.
// The prelude stays on one line so compiler errors carry the author's own line numbers.
const PRELUDE =
  'struct Piko { resolution: vec2f, mouse: vec2f, time: f32, delta: f32, frame: u32, mouse_down: u32, ' +
  'clicks: array<vec4f, 8>, trail: array<vec4f, 32>, } ' +
  '@group(0) @binding(0) var<uniform> piko: Piko; ';
const POSTLUDE = `
@vertex
fn piko_vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let xy = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
}
@fragment
fn piko_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let keep = piko.frame;
    /*piko_props*/
    return vec4f(piko_main(position.xy).rgb, 1.0);
}
`;
const CLICKS = 8;
const TRAIL = 32;
const UNIFORM_FLOATS = 8 + (CLICKS + TRAIL) * 4;
const NEVER = -100000;

const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (id) => document.getElementById(id);
const clamp = (v, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));
const ease = (t) => t * t * (3 - 2 * t);

async function openGpu() {
  if (!navigator.gpu) return null;
  try {
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) return null;
    return { device: await adapter.requestDevice(), format: navigator.gpu.getPreferredCanvasFormat() };
  } catch {
    return null;
  }
}

// A wallpaper's settings reach its shader as `piko_props`, one field each: a slider is an
// f32, a switch or a choice a u32, a colour a vec3f. Same rules as the engine.
const wgslType = (property) => (property.type === 'slider' ? 'f32' : property.type === 'color' ? 'vec3f' : 'u32');

function propsDeclaration(properties) {
  if (!properties.length) return '';
  const members = properties.map((p) => `${p.name}: ${wgslType(p)}`).join(', ');
  return `struct piko_props_t { ${members} } @group(0) @binding(1) var<uniform> piko_props: piko_props_t; `;
}

/** The bytes of `piko_props` at the manifest's defaults, in WGSL's uniform layout. */
function propsBytes(properties) {
  if (!properties.length) return null;
  const up = (n, to) => Math.ceil(n / to) * to;
  let size = 0;
  const offsets = properties.map((p) => {
    const colour = p.type === 'color';
    size = up(size, colour ? 16 : 4);
    const at = size;
    size += colour ? 12 : 4;
    return at;
  });
  const data = new DataView(new ArrayBuffer(up(size, 16)));
  properties.forEach((p, i) => {
    const value = p.default;
    if (p.type === 'slider') data.setFloat32(offsets[i], value, true);
    else if (p.type === 'color') [1, 3, 5].forEach((at, c) => data.setFloat32(offsets[i] + c * 4, parseInt(value.slice(at, at + 2), 16) / 255, true));
    else if (p.type === 'select') data.setUint32(offsets[i], Math.max(0, p.options.indexOf(value)), true);
    else data.setUint32(offsets[i], value ? 1 : 0, true);
  });
  return data.buffer;
}

async function compile(gpu, source, properties) {
  const { device, format } = gpu;
  device.pushErrorScope('validation');
  const touch = properties.length ? `let keep_props = piko_props.${properties[0].name};` : '';
  const code = `${PRELUDE}${propsDeclaration(properties)}${source}\n${POSTLUDE.replace('/*piko_props*/', touch)}`;
  const module = device.createShaderModule({ code });
  const info = await module.getCompilationInfo();
  let pipeline = null;
  try {
    pipeline = await device.createRenderPipelineAsync({
      layout: 'auto',
      vertex: { module, entryPoint: 'piko_vs' },
      fragment: { module, entryPoint: 'piko_fs', targets: [{ format }] },
    });
  } catch {
    // Reported through the error scope and the compilation info below.
  }
  await device.popErrorScope();
  const first = info.messages.find((m) => m.type === 'error');
  if (first || !pipeline) throw new Error(first ? `line ${first.lineNum}: ${first.message}` : 'did not compile');
  return { pipeline, props: propsBytes(properties) };
}

/** What the pointer did lately on one screen, as the engine keeps it: newest first. */
class Pointer {
  constructor() {
    this.clicks = new Float32Array(CLICKS * 4);
    this.trail = new Float32Array(TRAIL * 4);
    for (const list of [this.clicks, this.trail]) {
      for (let i = 0; i < list.length; i += 4) list.set([-1, -1, NEVER, 0], i);
    }
    this.position = null;
    this.down = false;
    this.pressed = false;
    this.seen = false;
  }

  record(time) {
    if (!this.position) {
      this.pressed = false;
      return;
    }
    const [x, y] = this.position;
    if (time - this.trail[2] >= 1 / 30) Pointer.push(this.trail, x, y, time);
    if (this.down && !this.pressed && this.seen) Pointer.push(this.clicks, x, y, time);
    this.pressed = this.down;
    this.seen = true;
  }

  static push(list, x, y, time) {
    list.copyWithin(4, 0, list.length - 4);
    list.set([x, y, time, 0], 0);
  }
}
const NO_POINTER = new Pointer();

/** One canvas drawing one shader. */
class Surface {
  constructor(canvas, gpu) {
    this.canvas = canvas;
    this.device = gpu.device;
    this.context = canvas.getContext('webgpu');
    this.context.configure({ device: gpu.device, format: gpu.format, alphaMode: 'opaque' });
    this.data = new ArrayBuffer(UNIFORM_FLOATS * 4);
    this.floats = new Float32Array(this.data);
    this.ints = new Uint32Array(this.data);
    this.uniforms = gpu.device.createBuffer({ size: this.data.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    this.pipeline = null;
    this.bindGroup = null;
  }

  use({ pipeline, props }) {
    const entries = [{ binding: 0, resource: { buffer: this.uniforms } }];
    if (props) {
      const buffer = this.device.createBuffer({ size: props.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      this.device.queue.writeBuffer(buffer, 0, props);
      entries.push({ binding: 1, resource: { buffer } });
    }
    this.bindGroup = this.device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries });
    this.pipeline = pipeline;
  }

  size(width, height) {
    width = Math.max(1, Math.round(width));
    height = Math.max(1, Math.round(height));
    if (this.canvas.width !== width) this.canvas.width = width;
    if (this.canvas.height !== height) this.canvas.height = height;
  }

  draw(time, delta, frame, pointer = NO_POINTER) {
    if (!this.pipeline) return;
    const f = this.floats;
    f[0] = this.canvas.width;
    f[1] = this.canvas.height;
    const known = pointer.trail[2] > NEVER;
    f[2] = known ? pointer.trail[0] : -1;
    f[3] = known ? pointer.trail[1] : -1;
    f[4] = time;
    f[5] = delta;
    this.ints[6] = frame;
    this.ints[7] = pointer.pressed ? 1 : 0;
    f.set(pointer.clicks, 8);
    f.set(pointer.trail, 8 + CLICKS * 4);
    this.device.queue.writeBuffer(this.uniforms, 0, this.data);

    const encoder = this.device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{ view: this.context.getCurrentTexture().createView(), loadOp: 'clear', storeOp: 'store' }],
    });
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    pass.draw(3);
    pass.end();
    this.device.queue.submit([encoder.finish()]);
  }
}

// ---------------------------------------------------------------------------------------
// The scenes
// ---------------------------------------------------------------------------------------

// Where the set stands in each chapter. x and y are fractions of the viewport, z is in
// pixels, angles in degrees. The four amounts say how far a scene's own trick has played:
// layers pulled apart, side monitors out, wallpapers in orbit, window on the screen.
const BASE = { x: 0, y: 0, z: 0, rx: 0, ry: 0, rz: 0, s: 1, explode: 0, side: 0, ring: 0, cover: 0, fog: 0 };
const WIDE = {
  hero: { x: 0.22, y: -0.01, rx: 7, ry: -24, rz: 1.5, s: 0.94 },
  layers: { x: 0.17, y: 0.02, rx: 10, ry: -50, s: 0.86, explode: 1 },
  multi: { x: 0.21, y: -0.02, z: -100, rx: 6, ry: 0, s: 0.45, side: 1 },
  gallery: { x: 0.19, y: -0.13, rx: 3, ry: 0, s: 0.66, ring: 1 },
  cover: { x: 0.19, y: 0, rx: 6, ry: -30, s: 0.9, cover: 1 },
  compare: { x: 0, y: -0.02, z: -1300, rx: 0, ry: 0, s: 1.4, fog: 0.8 },
  final: { x: 0, y: -0.17, rx: 14, ry: 0, s: 0.74 },
};
const NARROW = {
  hero: { y: -0.2, rx: 6, ry: -16, rz: 1, s: 1 },
  layers: { x: 0.06, y: -0.19, rx: 8, ry: -44, s: 0.9, explode: 1 },
  multi: { y: -0.2, z: -80, rx: 5, s: 0.46, side: 1 },
  gallery: { y: -0.27, rx: 3, s: 0.86, ring: 1 },
  cover: { y: -0.19, rx: 6, ry: -22, s: 0.92, cover: 1 },
  compare: { y: -0.05, z: -900, s: 1.3, fog: 0.82 },
  final: { y: -0.24, rx: 12, s: 0.9 },
};
const HERO_WALLPAPER = 'piko.nebula';
const SIDE_WALLPAPERS = ['piko.tide', 'piko.outrun'];
const FADE_MS = 450;

async function main() {
  const root = document.documentElement;
  const wallpapers = await fetch('wallpapers.json').then((r) => r.json()).catch(() => []);
  const indexOf = new Map(wallpapers.map((w, i) => [w.id, i]));
  const gpu = await openGpu();
  if (gpu) root.classList.add('has-gpu');

  // The sheet of stills (docs/images/wallpapers.webp): six across, in the same order.
  const rows = Math.max(1, Math.ceil(wallpapers.length / 6));
  const sheetSize = `622.73% ${((rows * 198 + (rows - 1) * 16) / 198) * 100}%`;
  const still = (element, index) => {
    element.style.backgroundSize = sheetSize;
    element.style.backgroundPosition = `${(index % 6) * 20}% ${rows > 1 ? (Math.floor(index / 6) / (rows - 1)) * 100 : 0}%`;
  };

  // ----- Elements
  const rig = $('rig');
  const mon = $('mon');
  const glow = $('glow');
  const left = $('mon-left');
  const right = $('mon-right');
  const clock = $('layer-clock');
  const icons = $('layer-icons');
  const cover = $('cover');
  const ring = $('ring');
  const touch = $('touch');
  const hud = $('hud');
  const meter = $('meter');
  const compareInner = $('compare-inner');

  $('count').textContent = String(wallpapers.length);

  // ----- Clock on the monitor
  const tick = () => {
    const now = new Date();
    $('clock-time').textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    $('clock-date').textContent = now.toLocaleDateString(root.lang, { weekday: 'long', day: 'numeric', month: 'long' });
  };
  tick();
  setInterval(tick, 5000);

  // ----- Screens
  const pointer = new Pointer();
  const screenCanvases = [...$('screen').querySelectorAll('canvas')];
  const make = (canvas) => (gpu ? new Surface(canvas, gpu) : null);
  const mainSurfaces = screenCanvases.map(make);
  const glowSurface = make(glow.querySelector('canvas'));
  const sideSurfaces = [left, right].map((m) => make(m.querySelector('canvas')));

  const loaded = new Map();
  const load = (id) => {
    if (!loaded.has(id)) {
      const item = wallpapers[indexOf.get(id)];
      loaded.set(id, fetch(`wallpapers/${id}.wgsl`).then((r) => r.text()).then((source) => compile(gpu, source, item.properties)));
    }
    return loaded.get(id);
  };

  const engine = { time: reducedMotion ? 24 : 0, frame: 0, wanted: !reducedMotion, covered: false, fps: 0, dirty: true };
  let front = 0;
  let fading = false;
  let fadeTimer = 0;
  let showing = null;
  let ticket = 0;

  async function show(id) {
    if (id === showing || !indexOf.has(id)) return;
    showing = id;
    const index = indexOf.get(id);
    updateHud();
    if (!gpu) {
      still($('screen'), index);
      still(glow, index);
      return;
    }
    const mine = ++ticket;
    let entry;
    try {
      entry = await load(id);
    } catch (error) {
      console.warn(`${id}: ${error.message}`);
      return;
    }
    if (mine !== ticket) return;

    const first = mainSurfaces[front].pipeline === null;
    const next = first ? front : 1 - front;
    const from = screenCanvases[front];
    const to = screenCanvases[next];
    mainSurfaces[next].use(entry);
    glowSurface.use(entry);
    clearTimeout(fadeTimer);
    if (first) {
      to.style.opacity = '1';
    } else {
      // A fade that is still running ends here, so the new one starts from a whole picture.
      from.style.transition = 'none';
      from.style.opacity = '1';
      from.style.zIndex = '1';
      to.style.transition = 'none';
      to.style.opacity = '0';
      to.style.zIndex = '2';
      mainSurfaces[next].draw(engine.time, 0, engine.frame, pointer);
      void to.offsetWidth;
      to.style.transition = reducedMotion ? 'none' : `opacity ${FADE_MS}ms ease`;
      to.style.opacity = '1';
      front = next;
      fading = true;
      fadeTimer = setTimeout(() => {
        fading = false;
        from.style.opacity = '0';
      }, reducedMotion ? 0 : FADE_MS);
    }
    engine.dirty = true;
  }

  SIDE_WALLPAPERS.forEach((id, i) => {
    const monitor = [left, right][i];
    const index = indexOf.get(id) ?? i;
    still(monitor.querySelector('.screen'), index);
    if (gpu && indexOf.has(id)) {
      load(id).then((entry) => {
        sideSurfaces[i].use(entry);
        monitor.querySelector('canvas').style.opacity = '1';
        engine.dirty = true;
      }).catch((error) => console.warn(`${id}: ${error.message}`));
    }
  });

  const sizeSurfaces = () => {
    if (!gpu) return;
    const dpr = Math.min(devicePixelRatio || 1, 1.5);
    const box = screenCanvases[0];
    for (const surface of mainSurfaces) surface.size(box.clientWidth * dpr, box.clientHeight * dpr);
    // The side monitors are drawn at about half size on screen; the glow is a blur.
    for (const surface of sideSurfaces) surface.size(box.clientWidth * dpr * 0.5, box.clientHeight * dpr * 0.5);
    glowSurface.size(96, 54);
    engine.dirty = true;
  };

  // ----- The pointer on the screen, in the screen's own pixels
  const toScreen = (event) => {
    const canvas = screenCanvases[0];
    return [(event.offsetX / touch.clientWidth) * canvas.width, (event.offsetY / touch.clientHeight) * canvas.height];
  };
  touch.addEventListener('pointermove', (event) => { pointer.position = toScreen(event); });
  touch.addEventListener('pointerdown', (event) => { pointer.position = toScreen(event); pointer.down = true; });
  touch.addEventListener('pointerup', () => { pointer.down = false; });
  touch.addEventListener('pointerleave', () => { pointer.down = false; pointer.position = null; });

  // ----- HUD
  const running = () => gpu && engine.wanted && !engine.covered && !document.hidden;
  function updateHud() {
    $('hud-name').textContent = wallpapers[indexOf.get(showing)]?.name ?? 'Wallpaper';
    const state = !gpu ? 'still image' : engine.covered ? 'covered' : !engine.wanted ? 'paused' : engine.fps ? `${engine.fps} fps` : 'running';
    hud.dataset.state = !gpu ? 'still' : running() ? 'running' : 'paused';
    $('hud-state').textContent = state;
    hud.setAttribute('aria-pressed', String(!engine.wanted));
    meter.textContent = String(running() ? engine.fps : 0);
  }
  if (gpu) {
    hud.addEventListener('click', () => {
      engine.wanted = !engine.wanted;
      updateHud();
    });
  } else {
    hud.disabled = true;
  }

  // ----- The orbit of wallpapers
  const cards = wallpapers.map((item, index) => {
    const card = document.createElement('button');
    card.type = 'button';
    card.className = 'card';
    card.title = item.name;
    card.setAttribute('aria-label', item.name);
    card.setAttribute('aria-pressed', 'false');
    still(card, index);
    card.addEventListener('click', () => scrollToCard(index));
    ring.append(card);
    return card;
  });
  let selected = -1;
  const select = (index) => {
    if (index === selected) return;
    cards[selected]?.setAttribute('aria-pressed', 'false');
    selected = index;
    cards[index]?.setAttribute('aria-pressed', 'true');
    const item = wallpapers[index];
    if (!item) return;
    $('now-name').textContent = item.name;
    $('now-about').textContent = item.description;
    $('now-hint').hidden = !item.interactive || !gpu;
  };
  select(0);

  // ----- Chapters
  const sections = [...document.querySelectorAll('[data-key]')].map((element) => ({
    element,
    key: element.dataset.key,
    say: element.querySelector('.say-inner'),
    top: 0,
    height: 1,
  }));
  const galleryIndex = sections.findIndex((s) => s.key === 'gallery');
  let narrow = false;
  let mw = 1;
  let mh = 1;
  const measure = () => {
    narrow = matchMedia('(max-width: 860px)').matches;
    for (const section of sections) {
      const box = section.element.getBoundingClientRect();
      section.top = box.top + scrollY;
      section.height = box.height;
    }
    mw = mon.offsetWidth;
    mh = mon.offsetHeight;
    root.style.setProperty('--cw', `${Math.round(clamp(innerWidth * 0.1, 84, 136))}px`);
    sizeSurfaces();
  };
  new ResizeObserver(measure).observe(document.body);
  measure();

  const dots = sections.map((section, index) => {
    const dot = document.createElement('button');
    dot.type = 'button';
    dot.className = 'dot';
    dot.setAttribute('aria-label', section.element.dataset.label);
    dot.title = section.element.dataset.label;
    dot.addEventListener('click', () => scrollTo({ top: index === 0 ? 0 : section.top + (section.key === 'compare' ? -40 : 0), behavior: reducedMotion ? 'auto' : 'smooth' }));
    $('dots').append(dot);
    return dot;
  });

  const blendOf = (section) => Math.min(0.5, (0.7 * innerHeight) / section.height);
  function scrollToCard(index) {
    const section = sections[galleryIndex];
    const u = (index / Math.max(1, wallpapers.length - 1)) * (1 - blendOf(section));
    scrollTo({ top: section.top + u * section.height - innerHeight / 2 + 2, behavior: reducedMotion ? 'auto' : 'smooth' });
  }

  const keyOf = (name) => ({ ...BASE, ...(narrow ? NARROW : WIDE)[name] });
  const fields = Object.keys(BASE);
  const current = { ...keyOf('hero'), f: 0 };
  const target = { ...current };
  let active = 0;

  function aim() {
    const centre = scrollY + innerHeight / 2;
    let i = sections.findIndex((s) => centre < s.top + s.height);
    if (i < 0) i = sections.length - 1;
    const section = sections[i];
    const u = clamp((centre - section.top) / section.height);
    const blend = blendOf(section);
    const t = i < sections.length - 1 ? ease(clamp((u - (1 - blend)) / blend)) : 0;
    const a = keyOf(section.key);
    const b = keyOf(sections[Math.min(i + 1, sections.length - 1)].key);
    for (const field of fields) target[field] = a[field] + (b[field] - a[field]) * t;
    if (i === galleryIndex) target.f = clamp(u / (1 - blend)) * (wallpapers.length - 1);
    else if (i < galleryIndex) target.f = 0;
    if (i !== active) {
      dots[active]?.removeAttribute('aria-current');
      active = i;
    }
    dots[i]?.setAttribute('aria-current', 'true');
  }

  // ----- Parallax from the pointer, for devices that have one
  const tilt = { x: 0, y: 0, tx: 0, ty: 0 };
  if (!reducedMotion && matchMedia('(pointer: fine)').matches) {
    addEventListener('pointermove', (event) => {
      tilt.tx = (event.clientX / innerWidth) * 2 - 1;
      tilt.ty = (event.clientY / innerHeight) * 2 - 1;
    }, { passive: true });
  }

  // ----- Numbers that count up when the comparison arrives
  let counted = false;
  const countUp = () => {
    counted = true;
    for (const element of document.querySelectorAll('[data-count]')) {
      const goal = Number(element.dataset.count);
      const decimals = (element.dataset.count.split('.')[1] ?? '').length;
      const { prefix = '', suffix = '' } = element.dataset;
      const started = performance.now();
      const step = (now) => {
        const t = reducedMotion ? 1 : clamp((now - started) / 900);
        element.textContent = `${prefix}${(goal * ease(t)).toFixed(decimals)}${suffix}`;
        if (t < 1) requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    }
  };

  // ----- One loop for everything
  const fog = document.createElement('div');
  fog.className = 'fog';
  fog.style.cssText = 'position:fixed;inset:0;z-index:0;pointer-events:none;background:#07080c;opacity:0';
  $('world').after(fog);

  const started = performance.now();
  let last = 0;
  let fpsFrames = 0;
  let fpsSince = 0;
  let wasRunning = false;

  function frame(now) {
    const dt = last ? Math.min((now - last) / 1000, 0.1) : 0;
    last = now;

    // Where things should be, and a step towards it.
    aim();
    const k = reducedMotion ? 1 : 1 - Math.exp(-dt * 7);
    for (const field of fields) current[field] += (target[field] - current[field]) * k;
    current.f += (target.f - current.f) * k;
    tilt.x += (tilt.tx - tilt.x) * k * 0.6;
    tilt.y += (tilt.ty - tilt.y) * k * 0.6;
    const intro = reducedMotion ? 1 : 1 - Math.pow(1 - clamp((now - started) / 1600), 3);

    const { x, y, z, rx, ry, rz, s, explode, side, ring: orbit, cover: lid } = current;
    const px = x * innerWidth;
    const py = y * innerHeight;
    rig.style.transform =
      `translate3d(${px}px, ${py}px, ${z - (1 - intro) * 1100}px) ` +
      `rotateX(${rx - tilt.y * 3}deg) rotateY(${ry + tilt.x * 5 - (1 - intro) * 70}deg) rotateZ(${rz}deg) scale(${s})`;
    fog.style.opacity = String(Math.max(current.fog, 1 - intro));

    const out = ease(clamp(side));
    left.style.transform = `translateX(${-out * 100}%) translateX(${-out * mw * 0.03}px) rotateY(${out * 38}deg) scale(0.8)`;
    right.style.transform = `translateX(${out * 100}%) translateX(${out * mw * 0.03}px) rotateY(${-out * 38}deg) scale(0.8)`;
    left.style.opacity = right.style.opacity = String(clamp(side * 1.6));
    root.style.setProperty('--badges', String(clamp((side - 0.5) * 2)));

    clock.style.transform = `translateZ(${explode * mw * 0.1 + 0.5}px)`;
    icons.style.transform = `translateZ(${explode * mw * 0.21 + 0.6}px)`;
    root.style.setProperty('--tags', String(clamp((explode - 0.55) * 2.4)));

    const landed = ease(clamp(lid));
    cover.style.transform = `translate3d(${(1 - landed) * 24}%, ${(1 - landed) * -12}%, ${mw * 0.03 + (1 - landed) * mw * 0.75}px)`;
    cover.style.opacity = String(clamp(lid * 2.4));
    glow.style.opacity = String(0.85 * intro * (1 - clamp(lid * 1.3)));

    // The orbit: cards on a tilted circle under the monitor, the nearest one enlarged.
    const count = cards.length;
    const radius = Math.min(innerWidth * (narrow ? 0.62 : 0.27), 520) * (0.3 + 0.7 * orbit);
    ring.style.transform = `translate3d(${px}px, ${py + s * mh * 0.5 + mw * (narrow ? 0.2 : 0.11)}px, ${z}px) rotateX(-12deg)`;
    ring.inert = orbit < 0.5;
    for (let i = 0; i < count; i++) {
      const angle = ((i - current.f) / count) * Math.PI * 2;
      const near = Math.max(0, 1 - Math.abs(i - current.f));
      const depth = Math.cos(angle);
      cards[i].style.transform = `translate3d(${Math.sin(angle) * radius}px, ${-near * 10}px, ${depth * radius}px) scale(${1 + near * 0.45})`;
      cards[i].style.opacity = String(orbit * (0.22 + 0.78 * ((depth + 1) / 2) ** 1.5));
    }
    if (orbit > 0.5) select(clamp(Math.round(current.f), 0, count - 1));
    show(active < galleryIndex ? HERO_WALLPAPER : wallpapers[selected]?.id ?? HERO_WALLPAPER);

    // The words fade as their chapter arrives and leaves.
    for (const section of sections) {
      if (!section.say) continue;
      if (section.key === 'compare') continue;
      const off = Math.abs(section.say.parentElement.getBoundingClientRect().top) / innerHeight;
      const visible = 1 - clamp((off - 0.1) / 0.35);
      section.say.style.opacity = String(visible * intro);
      section.say.style.transform = `translate3d(0, ${(1 - visible * intro) * 28}px, 0)`;
      section.say.style.visibility = visible > 0.01 ? 'visible' : 'hidden';
    }
    const arrival = clamp((innerHeight - compareInner.getBoundingClientRect().top) / (innerHeight * 0.75));
    compareInner.style.transform = `translate3d(0, ${(1 - arrival) * 70}px, 0) rotateX(${(1 - arrival) * 18}deg)`;
    compareInner.style.opacity = String(clamp(arrival * 1.4));
    if (!counted && arrival > 0.75) countUp();

    // Draw the wallpapers, unless something covers them.
    const covered = lid > 0.93;
    if (covered !== engine.covered) {
      engine.covered = covered;
      updateHud();
    }
    const live = running();
    if (live !== wasRunning) {
      wasRunning = live;
      fpsFrames = 0;
      fpsSince = now;
      if (!live) engine.fps = 0;
      updateHud();
    }
    if (gpu && (live || engine.dirty)) {
      const delta = live ? dt : 0;
      if (live) {
        engine.time += dt;
        pointer.record(engine.time);
      }
      engine.frame += 1;
      mainSurfaces[front].draw(engine.time, delta, engine.frame, pointer);
      if (fading) mainSurfaces[1 - front].draw(engine.time, delta, engine.frame, pointer);
      if (side > 0.02 || engine.dirty) for (const surface of sideSurfaces) surface.draw(engine.time, delta, engine.frame);
      if (engine.frame % 2 === 0 || engine.dirty) glowSurface.draw(engine.time, delta, engine.frame);
      engine.dirty = false;
      if (live) {
        fpsFrames += 1;
        if (now - fpsSince >= 1000) {
          engine.fps = Math.round((fpsFrames * 1000) / (now - fpsSince));
          fpsFrames = 0;
          fpsSince = now;
          updateHud();
        }
      }
    }
    requestAnimationFrame(frame);
  }

  updateHud();
  requestAnimationFrame(frame);
}

// ---------------------------------------------------------------------------------------
// Piko and Lively on the same PC: the same numbers as the chart in the README
// ---------------------------------------------------------------------------------------

// Megabytes for Piko, Lively and Wallpaper Engine: video memory, then memory (commit size).
// Wallpaper Engine is estimated from published numbers, and null where there are none.
const FOOTPRINT = [
  ['Running, nothing on screen', [0, 36, null], [3, 142, null]],
  ['A 4K photo on 3 monitors', [0, 664, null], [7, 1145, null]],
  ['A video on 1 monitor', [127, 262, 150], [117, 499, 250]],
  ['The same video on 3 monitors', [197, 637, 400], [116, 1146, 450]],
  ['That video, paused for 10 s', [0, 637, 400], [10, 1128, 450]],
];

function footprint() {
  const table = $('footprint');
  if (!table) return;
  const body = table.tBodies[0];
  const rows = FOOTPRINT.map(([label]) => {
    const row = body.insertRow();
    row.innerHTML = '<th scope="row"></th><td class="fp-track" aria-hidden="true"><i class="fp-bar fp-piko"></i><i class="fp-bar fp-lively"></i><i class="fp-bar fp-we"></i></td><td class="fp-num"></td>';
    row.cells[0].textContent = label;
    return row;
  });
  const buttons = [...document.querySelectorAll('[data-measure]')];
  const mb = (n) => `${n.toLocaleString('en-US')} MB`;
  const show = (measure) => {
    const at = measure === 'vram' ? 1 : 2;
    const max = measure === 'vram' ? 700 : 1200;
    const pct = (n) => `${(Math.min(n, max) / max) * 100}%`;
    FOOTPRINT.forEach((entry, i) => {
      const [piko, lively, we] = entry[at];
      const [barPiko, barLively, barWe] = rows[i].cells[1].children;
      barPiko.style.width = pct(piko);
      barLively.style.width = pct(lively);
      barWe.hidden = we === null;
      if (we !== null) barWe.style.width = pct(we);
      const estimate = we === null ? 'no data' : `~${mb(we)}*`;
      rows[i].cells[2].innerHTML = `<b>${mb(piko)}</b> / ${mb(lively)} / <span class="fp-est">${estimate}</span>`;
    });
    for (const button of buttons) button.setAttribute('aria-pressed', String(button.dataset.measure === measure));
  };
  for (const button of buttons) button.addEventListener('click', () => show(button.dataset.measure));
  show('vram');
}

footprint();
main();
