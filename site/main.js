// Runs the bundled shader wallpapers in the browser with WebGPU, wrapped exactly the way
// crates/piko-render wraps them, and pauses them the way the engine does: whenever nobody
// can see the result.

// Kept in step with SHADER_PRELUDE and SHADER_POSTLUDE in crates/piko-render/src/shader_content.rs.
// The prelude stays on one line so compiler errors carry the author's own line numbers.
const PRELUDE =
  'struct Piko { resolution: vec2f, mouse: vec2f, time: f32, delta: f32, frame: u32, } ' +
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
    return vec4f(piko_main(position.xy).rgb, 1.0);
}
`;

const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;

/** One canvas showing one shader. It only draws while `wanted` and on screen. */
class ShaderView {
  constructor(canvas, device, format, { maxScale = 1.5, onState } = {}) {
    this.canvas = canvas;
    this.device = device;
    this.format = format;
    this.maxScale = maxScale;
    this.onState = onState ?? (() => {});
    this.context = canvas.getContext('webgpu');
    this.context.configure({ device, format, alphaMode: 'opaque' });
    this.uniforms = device.createBuffer({
      size: 32,
      usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
    });
    this.data = new ArrayBuffer(32);
    this.floats = new Float32Array(this.data);
    this.ints = new Uint32Array(this.data);
    this.pipeline = null;
    this.bindGroup = null;
    this.time = reducedMotion ? 24 : 0;
    this.frame = 0;
    this.mouse = [-1, -1];
    this.wanted = !reducedMotion;
    this.onScreen = false;
    this.raf = 0;
    this.last = 0;
    this.fps = 0;
    this.fpsFrames = 0;
    this.fpsSince = 0;

    new ResizeObserver(() => this.resize()).observe(canvas);
    new IntersectionObserver(([entry]) => {
      this.onScreen = entry.isIntersecting;
      this.sync();
    }, { threshold: 0.02 }).observe(canvas);
    document.addEventListener('visibilitychange', () => this.sync());
    this.resize();
  }

  get scale() {
    return Math.min(devicePixelRatio || 1, this.maxScale);
  }

  resize() {
    const width = Math.max(1, Math.round(this.canvas.clientWidth * this.scale));
    const height = Math.max(1, Math.round(this.canvas.clientHeight * this.scale));
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
      if (!this.raf) this.draw(0);
    }
  }

  /** Compiles `source`. Returns null on success or the compiler's message. */
  async load(source) {
    const { device } = this;
    device.pushErrorScope('validation');
    const module = device.createShaderModule({ code: `${PRELUDE}${source}\n${POSTLUDE}` });
    const info = await module.getCompilationInfo();
    let pipeline = null;
    try {
      pipeline = await device.createRenderPipelineAsync({
        layout: 'auto',
        vertex: { module, entryPoint: 'piko_vs' },
        fragment: { module, entryPoint: 'piko_fs', targets: [{ format: this.format }] },
      });
    } catch {
      // Reported through the error scope and the compilation info below.
    }
    const scopeError = await device.popErrorScope();
    const first = info.messages.find((m) => m.type === 'error');
    if (first) return `line ${first.lineNum}: ${first.message}`;
    if (!pipeline) return scopeError?.message ?? 'The shader did not compile.';

    this.pipeline = pipeline;
    this.bindGroup = device.createBindGroup({
      layout: pipeline.getBindGroupLayout(0),
      entries: [{ binding: 0, resource: { buffer: this.uniforms } }],
    });
    if (!this.raf) this.draw(0);
    this.sync();
    return null;
  }

  get running() {
    return this.wanted && this.onScreen && !document.hidden && this.pipeline !== null;
  }

  /** Why the view is not drawing, in the engine's terms. */
  get reason() {
    if (!this.wanted) return 'user';
    if (document.hidden || !this.onScreen) return 'hidden';
    return null;
  }

  sync() {
    if (this.running && !this.raf) {
      this.last = 0;
      this.fpsSince = 0;
      this.raf = requestAnimationFrame((now) => this.tick(now));
    } else if (!this.running && this.raf) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
    }
    this.onState(this);
  }

  tick(now) {
    const delta = this.last ? Math.min((now - this.last) / 1000, 0.1) : 0;
    this.last = now;
    this.time += delta;
    this.draw(delta);

    this.fpsFrames += 1;
    if (!this.fpsSince) this.fpsSince = now;
    if (now - this.fpsSince >= 1000) {
      this.fps = Math.round((this.fpsFrames * 1000) / (now - this.fpsSince));
      this.fpsFrames = 0;
      this.fpsSince = now;
      this.onState(this);
    }
    this.raf = this.running ? requestAnimationFrame((next) => this.tick(next)) : 0;
  }

  draw(delta) {
    if (!this.pipeline) return;
    this.floats[0] = this.canvas.width;
    this.floats[1] = this.canvas.height;
    this.floats[2] = this.mouse[0];
    this.floats[3] = this.mouse[1];
    this.floats[4] = this.time;
    this.floats[5] = delta;
    this.ints[6] = this.frame++;
    this.device.queue.writeBuffer(this.uniforms, 0, this.data);

    const encoder = this.device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{
        view: this.context.getCurrentTexture().createView(),
        loadOp: 'clear',
        storeOp: 'store',
      }],
    });
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    pass.draw(3);
    pass.end();
    this.device.queue.submit([encoder.finish()]);
  }

  trackPointer(element) {
    element.addEventListener('pointermove', (event) => {
      const box = this.canvas.getBoundingClientRect();
      this.mouse = [(event.clientX - box.left) * this.scale, (event.clientY - box.top) * this.scale];
    });
    element.addEventListener('pointerleave', () => { this.mouse = [-1, -1]; });
  }
}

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

const $ = (id) => document.getElementById(id);
const kilobytes = (bytes) => `${(bytes / 1024).toFixed(1)} KB`;

function startClock() {
  const time = $('clock-time');
  const date = $('clock-date');
  const update = () => {
    const now = new Date();
    time.textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    date.textContent = now.toLocaleDateString(document.documentElement.lang, { weekday: 'long', day: 'numeric', month: 'long' });
  };
  update();
  setInterval(update, 5000);
}

function setEngine(state, text, mirror) {
  const button = $('engine');
  button.dataset.state = state;
  $('engine-text').textContent = text;
  $('engine-mirror').textContent = mirror;
}

async function main() {
  startClock();

  const desk = $('desk');
  const shelf = $('shelf');
  const caption = $('shelf-caption');
  const engine = $('engine');
  const wallpapers = await fetch('wallpapers.json').then((r) => r.json()).catch(() => []);
  const gpu = await openGpu();

  let hero = null;
  if (gpu) {
    const canvas = $('wallpaper');
    hero = new ShaderView(canvas, gpu.device, gpu.format, {
      onState(view) {
        engine.setAttribute('aria-pressed', String(!view.wanted));
        if (view.running) {
          setEngine('running', view.fps ? `Running at ${view.fps} fps` : 'Running', 'running, because you can see it');
        } else if (view.reason === 'user') {
          setEngine('paused', 'Paused by you', 'paused, because you paused it');
        } else {
          setEngine('paused', 'Paused, not visible', 'paused, and using no GPU time');
        }
      },
    });
    hero.trackPointer(desk);
    engine.addEventListener('click', () => {
      hero.wanted = !hero.wanted;
      hero.sync();
    });
    canvas.classList.add('is-live');
  } else {
    engine.disabled = true;
    setEngine('still', 'Still image', 'a still picture, because this browser has no WebGPU');
  }

  const sources = new Map();
  const sourceOf = (id) => {
    if (!sources.has(id)) sources.set(id, fetch(`wallpapers/${id}.wgsl`).then((r) => r.text()));
    return sources.get(id);
  };

  let current = null;
  async function show(index) {
    const item = wallpapers[index];
    if (!item || item === current) return;
    current = item;
    for (const thumb of shelf.children) thumb.setAttribute('aria-pressed', String(thumb.dataset.id === item.id));

    const where = hero
      ? `${kilobytes(item.bytes)} of WGSL, running live in your browser from the same file the installer ships.`
      : 'Your browser has no WebGPU, so this is a still. The app does not need a browser.';
    caption.replaceChildren(Object.assign(document.createElement('b'), { textContent: item.name }), ` ${item.description} ${where}`);

    if (hero) {
      const error = await hero.load(await sourceOf(item.id));
      if (error) console.warn(`${item.id}: ${error}`);
    } else {
      desk.dataset.still = item.id;
      desk.style.backgroundImage = `url(images/wallpapers.webp)`;
      desk.style.backgroundSize = '622.73% 316.16%';
      desk.style.backgroundPosition = `${(index % 6) * 20}% ${Math.floor(index / 6) * 50}%`;
    }
  }

  wallpapers.forEach((item, index) => {
    const thumb = document.createElement('button');
    thumb.type = 'button';
    thumb.className = 'thumb';
    thumb.dataset.id = item.id;
    thumb.title = item.name;
    thumb.setAttribute('aria-label', item.name);
    thumb.setAttribute('aria-pressed', 'false');
    thumb.style.backgroundPosition = `${(index % 6) * 20}% ${Math.floor(index / 6) * 50}%`;
    thumb.addEventListener('click', () => show(index));
    shelf.append(thumb);
  });
  await show(Math.max(0, wallpapers.findIndex((w) => w.id === 'piko.aurora')));

  startLab(gpu);
}

function startLab(gpu) {
  const source = $('lab-source');
  const status = $('lab-status');
  const say = (kind, text) => {
    status.dataset.kind = kind;
    status.textContent = text;
  };

  if (!gpu) {
    say('', 'This browser has no WebGPU, so there is no live preview here. The file works in the app as it is.');
    return;
  }

  const view = new ShaderView($('lab-canvas'), gpu.device, gpu.format, { maxScale: 1 });
  view.wanted = true;
  view.trackPointer(view.canvas);

  let version = 0;
  const compile = async () => {
    const mine = ++version;
    const error = await view.load(source.value);
    if (mine !== version) return;
    if (error) say('error', error);
    else say('ok', 'Compiled. This is what your desktop would show.');
  };
  let timer = 0;
  source.addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(compile, 250);
  });
  // Tab indents instead of leaving the editor; Escape releases focus for keyboard users.
  source.addEventListener('keydown', (event) => {
    if (event.key === 'Tab' && !event.shiftKey && !event.altKey && !event.ctrlKey) {
      event.preventDefault();
      source.setRangeText('    ', source.selectionStart, source.selectionEnd, 'end');
      source.dispatchEvent(new Event('input'));
    } else if (event.key === 'Escape') {
      source.blur();
    }
  });
  compile();
}

main();
