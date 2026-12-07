// The page sits on top of a live wallpaper, the way a desktop does. The bundled shaders run
// in the browser with WebGPU, wrapped exactly the way crates/piko-render wraps them, and
// they stop drawing when something covers them, the way the engine stops them.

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
    /*piko_props*/
    return vec4f(piko_main(position.xy).rgb, 1.0);
}
`;

const FADE_MS = 900;
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (id) => document.getElementById(id);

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

/** The bytes of `piko_props`, following WGSL's layout rules for uniform structs. */
function propsBytes(properties, values) {
  const up = (n, to) => Math.ceil(n / to) * to;
  let size = 0;
  const offsets = properties.map((p) => {
    const colour = p.type === 'color';
    size = up(size, colour ? 16 : 4);
    const at = size;
    size += colour ? 12 : 4;
    return at;
  });
  const data = new DataView(new ArrayBuffer(Math.max(16, up(size, 16))));
  properties.forEach((p, i) => {
    const value = values[p.name];
    if (p.type === 'slider') data.setFloat32(offsets[i], value, true);
    else if (p.type === 'color') [1, 3, 5].forEach((at, c) => data.setFloat32(offsets[i] + c * 4, parseInt(value.slice(at, at + 2), 16) / 255, true));
    else if (p.type === 'select') data.setUint32(offsets[i], Math.max(0, p.options.indexOf(value)), true);
    else data.setUint32(offsets[i], value ? 1 : 0, true);
  });
  return data.buffer;
}

/** Compiles one wallpaper. Resolves to `{ pipeline }` or `{ error }`. */
async function compile(gpu, source, properties = []) {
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
  const scopeError = await device.popErrorScope();
  const first = info.messages.find((m) => m.type === 'error');
  if (first) return { error: `line ${first.lineNum}: ${first.message}` };
  if (!pipeline) return { error: scopeError?.message ?? 'The shader did not compile.' };
  return { pipeline };
}

/** One canvas drawing one shader. */
class Layer {
  constructor(canvas, gpu) {
    this.canvas = canvas;
    this.device = gpu.device;
    this.context = canvas.getContext('webgpu');
    this.context.configure({ device: gpu.device, format: gpu.format, alphaMode: 'opaque' });
    this.uniforms = gpu.device.createBuffer({ size: 32, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    this.data = new ArrayBuffer(32);
    this.floats = new Float32Array(this.data);
    this.ints = new Uint32Array(this.data);
    this.pipeline = null;
    this.bindGroup = null;
    this.frame = 0;
  }

  /** `props` is the content of `piko_props`, or null for a shader without settings. */
  use(pipeline, props) {
    this.pipeline = pipeline;
    this.props = null;
    const entries = [{ binding: 0, resource: { buffer: this.uniforms } }];
    if (props) {
      this.props = this.device.createBuffer({ size: props.byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      this.device.queue.writeBuffer(this.props, 0, props);
      entries.push({ binding: 1, resource: { buffer: this.props } });
    }
    this.bindGroup = this.device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries });
  }

  setProps(props) {
    if (this.props && this.props.size === props.byteLength) this.device.queue.writeBuffer(this.props, 0, props);
  }

  resize(scale) {
    const width = Math.max(1, Math.round(this.canvas.clientWidth * scale));
    const height = Math.max(1, Math.round(this.canvas.clientHeight * scale));
    if (this.canvas.width !== width) this.canvas.width = width;
    if (this.canvas.height !== height) this.canvas.height = height;
  }

  draw(time, delta, mouse) {
    if (!this.pipeline) return;
    this.floats[0] = this.canvas.width;
    this.floats[1] = this.canvas.height;
    this.floats[2] = mouse[0];
    this.floats[3] = mouse[1];
    this.floats[4] = time;
    this.floats[5] = delta;
    this.ints[6] = this.frame++;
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

/** The wallpaper behind the page: two layers, one fading into the other. */
class Stage {
  constructor(element, gpu, onState) {
    this.gpu = gpu;
    this.onState = onState;
    this.layers = [...element.querySelectorAll('canvas')].map((canvas) => new Layer(canvas, gpu));
    this.front = 0;
    this.fading = false;
    this.fadeTimer = 0;
    this.ticket = 0;
    this.time = reducedMotion ? 24 : 0;
    this.mouse = [-1, -1];
    this.detail = 1;
    this.wanted = !reducedMotion;
    this.covered = false;
    this.raf = 0;
    this.last = 0;
    this.fps = 0;
    this.drawn = 0;
    this.fpsFrames = 0;
    this.fpsSince = 0;
    this.compiled = new Map();

    new ResizeObserver(() => this.resize()).observe(element);
    document.addEventListener('visibilitychange', () => this.sync());
    addEventListener('pointermove', (event) => {
      this.mouse = [event.clientX * this.scale, event.clientY * this.scale];
    }, { passive: true });
    document.documentElement.addEventListener('pointerleave', () => { this.mouse = [-1, -1]; });
    this.resize();
  }

  get scale() {
    return Math.min(devicePixelRatio || 1, 1.5) * this.detail;
  }

  /** Behind the blurred veil nobody can tell full resolution from half, so don't pay for it. */
  setDetail(detail) {
    if (detail === this.detail) return;
    this.detail = detail;
    this.resize();
  }

  resize() {
    for (const layer of this.layers) layer.resize(this.scale);
    if (!this.raf) this.draw(0);
  }

  get running() {
    return this.wanted && !this.covered && !document.hidden && this.layers[this.front].pipeline !== null;
  }

  get reason() {
    if (this.covered) return 'covered';
    if (!this.wanted) return 'user';
    return null;
  }

  /**
   * Fades to the shader in `source`. `key` names it in the cache; `properties` and `values`
   * are its settings, if it has any. Returns an error or null.
   */
  async show(key, source, properties = [], values = {}) {
    const ticket = ++this.ticket;
    if (!this.compiled.has(key)) this.compiled.set(key, compile(this.gpu, await source, properties));
    const result = await this.compiled.get(key);
    if (result.error) {
      this.compiled.delete(key);
      return result.error;
    }
    if (ticket !== this.ticket) return null;

    const first = this.layers[this.front].pipeline === null;
    const next = first ? this.front : 1 - this.front;
    const from = this.layers[this.front];
    const to = this.layers[next];
    to.use(result.pipeline, properties.length ? propsBytes(properties, values) : null);
    if (!first) {
      clearTimeout(this.fadeTimer);
      // A fade that is still running ends here, so the new one starts from a whole picture.
      from.canvas.style.transition = 'none';
      from.canvas.style.opacity = '1';
      to.canvas.style.transition = 'none';
      to.canvas.style.opacity = '0';
      to.canvas.style.zIndex = '2';
      from.canvas.style.zIndex = '1';
      to.draw(this.time, 0, this.mouse);
      void to.canvas.offsetWidth;
      to.canvas.style.transition = reducedMotion ? 'none' : `opacity ${FADE_MS}ms ease`;
      to.canvas.style.opacity = '1';
      this.front = next;
      this.fading = true;
      this.fadeTimer = setTimeout(() => {
        this.fading = false;
        from.canvas.style.opacity = '0';
      }, reducedMotion ? 0 : FADE_MS);
    } else {
      to.canvas.style.opacity = '1';
    }
    if (!this.raf) this.draw(0);
    this.sync();
    return null;
  }

  /** New values for the settings of the wallpaper on screen. */
  setProps(properties, values) {
    this.layers[this.front].setProps(propsBytes(properties, values));
    if (!this.raf) this.draw(0);
  }

  sync() {
    if (this.running && !this.raf) {
      this.last = 0;
      this.fpsSince = 0;
      this.fpsFrames = 0;
      this.raf = requestAnimationFrame((now) => this.tick(now));
    } else if (!this.running && this.raf) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
      this.fps = 0;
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
    this.drawn += 1;
    this.layers[this.front].draw(this.time, delta, this.mouse);
    if (this.fading) this.layers[1 - this.front].draw(this.time, delta, this.mouse);
  }
}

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

async function main() {
  startClock();
  document.documentElement.classList.add('is-ready');

  const stageElement = $('stage');
  const hud = $('hud');
  const editor = $('lab-source');
  const wallpapers = await fetch('wallpapers.json').then((r) => r.json()).catch(() => []);
  const byId = new Map(wallpapers.map((w, index) => [w.id, { ...w, index }]));
  const gpu = await openGpu();

  // What the page is showing: the wallpaper the visitor picked, unless a scene asks for its own.
  let picked = byId.has('piko.nebula') ? 'piko.nebula' : wallpapers[0]?.id;
  let scene = 'pick';
  let editorOk = true;
  const showingId = () => (scene === 'pick' ? picked : scene);
  const showingName = () => (scene === 'editor' ? 'my-shader.wgsl' : byId.get(showingId())?.name ?? 'Wallpaper');

  const setHud = (state, text) => {
    hud.dataset.state = state;
    $('hud-name').textContent = showingName();
    $('hud-state').textContent = text;
  };

  let stage = null;
  if (gpu) {
    stage = new Stage(stageElement, gpu, (s) => {
      hud.setAttribute('aria-pressed', String(!s.wanted));
      if (s.running) setHud('running', s.fps ? `${s.fps} fps` : 'running');
      else if (s.reason === 'covered') setHud('paused', 'paused, covered');
      else setHud('paused', 'paused');
    });
    hud.addEventListener('click', () => {
      stage.wanted = !stage.wanted;
      stage.sync();
    });
  } else {
    hud.disabled = true;
    stageElement.classList.add('is-still');
    $('hero-fine').textContent = 'This browser has no WebGPU, so the wallpaper behind the page is a still. The app does not need a browser.';
  }

  // What the visitor set each wallpaper's controls to, starting from the manifest's defaults.
  const chosen = new Map();
  const valuesOf = (item) => {
    if (!chosen.has(item.id)) chosen.set(item.id, Object.fromEntries(item.properties.map((p) => [p.name, p.default])));
    return chosen.get(item.id);
  };

  const sources = new Map();
  const sourceOf = (id) => {
    if (!sources.has(id)) sources.set(id, fetch(`wallpapers/${id}.wgsl`).then((r) => r.text()));
    return sources.get(id);
  };

  async function refresh() {
    if (!stage) {
      const item = byId.get(scene === 'editor' ? picked : showingId());
      if (item) stageElement.style.backgroundPosition = `${(item.index % 6) * 20}% ${Math.floor(item.index / 6) * 50}%`;
      setHud('still', 'still image');
      return;
    }
    if (scene === 'editor') {
      const source = editor.value;
      const error = await stage.show(`editor:${source}`, source);
      if (source !== editor.value) return;
      editorOk = !error;
      say(error ? 'error' : 'ok', error ?? 'Compiled. Look behind this window.');
    } else {
      const id = showingId();
      const item = byId.get(id);
      const error = await stage.show(id, sourceOf(id), item.properties, valuesOf(item));
      if (error) console.warn(`${id}: ${error}`);
    }
    stage.onState(stage);
  }

  // Scenes: the section crossing the middle of the screen decides the veil and the wallpaper.
  const veils = { none: 'none', dim: 'dim', blur: 'blur' };
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const veil = veils[entry.target.dataset.veil] ?? 'blur';
      document.documentElement.dataset.veil = veil;
      stage?.setDetail(veil === 'blur' ? 0.5 : 1);
      const wanted = entry.target.dataset.wallpaper;
      if (wanted && wanted !== scene) {
        scene = wanted;
        refresh();
      }
    }
  }, { rootMargin: '-50% 0px -50% 0px' });
  for (const section of document.querySelectorAll('.scene')) observer.observe(section);

  // The list of names: pointing at one puts it on the page.
  const names = $('names');
  const about = $('gallery-about');
  const controls = $('controls');
  const showControls = (item) => {
    const values = valuesOf(item);
    controls.replaceChildren(...item.properties.map((property) => {
      const label = document.createElement('label');
      label.className = `control control-${property.type}`;
      const input = document.createElement(property.type === 'select' ? 'select' : 'input');
      const readout = document.createElement('span');
      readout.className = 'control-value';
      if (property.type === 'slider') {
        Object.assign(input, { type: 'range', min: property.min, max: property.max, step: property.step ?? 'any', value: values[property.name] });
        readout.textContent = Number(values[property.name]).toFixed(1);
      } else if (property.type === 'color') {
        Object.assign(input, { type: 'color', value: values[property.name] });
      } else if (property.type === 'bool') {
        Object.assign(input, { type: 'checkbox', checked: values[property.name] });
      } else {
        input.append(...property.options.map((option) => new Option(option, option)));
        input.value = values[property.name];
      }
      input.addEventListener('input', () => {
        values[property.name] = property.type === 'slider' ? Number(input.value) : property.type === 'bool' ? input.checked : input.value;
        if (property.type === 'slider') readout.textContent = Number(input.value).toFixed(1);
        if (stage && scene === 'pick' && picked === item.id) stage.setProps(item.properties, values);
      });
      const name = document.createElement('span');
      name.className = 'control-name';
      name.textContent = property.label;
      label.append(name, input, readout);
      return label;
    }));
    controls.hidden = !stage || item.properties.length === 0;
  };
  const describe = (item) => {
    about.textContent = `${item.description} ${(item.bytes / 1024).toFixed(1)} KB of WGSL.`;
    showControls(item);
  };
  const pick = (id) => {
    if (id === picked) return;
    picked = id;
    for (const button of names.children) button.setAttribute('aria-pressed', String(button.dataset.id === id));
    describe(byId.get(id));
    if (scene === 'pick') refresh();
  };
  for (const item of wallpapers) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'name';
    button.dataset.id = item.id;
    button.textContent = item.name;
    button.setAttribute('aria-pressed', String(item.id === picked));
    // Resting on a name picks it; passing over one on the way to the controls does not.
    let rest = 0;
    button.addEventListener('pointerenter', (event) => {
      if (event.pointerType === 'mouse') rest = setTimeout(() => pick(item.id), 130);
    });
    button.addEventListener('pointerleave', () => clearTimeout(rest));
    button.addEventListener('focus', () => pick(item.id));
    button.addEventListener('click', () => pick(item.id));
    names.append(button);
  }

  if (byId.has(picked)) describe(byId.get(picked));

  // The editor.
  const status = $('lab-status');
  function say(kind, text) {
    status.dataset.kind = kind;
    status.textContent = text;
  }
  if (!gpu) say('', 'This browser has no WebGPU, so there is no live preview. The file works in the app as it is.');
  let timer = 0;
  editor.addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(() => { if (scene === 'editor') refresh(); }, 250);
  });
  // Tab indents instead of leaving the editor; Escape releases focus for keyboard users.
  editor.addEventListener('keydown', (event) => {
    if (event.key === 'Tab' && !event.shiftKey && !event.altKey && !event.ctrlKey) {
      event.preventDefault();
      editor.setRangeText('    ', editor.selectionStart, editor.selectionEnd, 'end');
      editor.dispatchEvent(new Event('input'));
    } else if (event.key === 'Escape') {
      editor.blur();
    }
  });

  startDemo(stage);
  await refresh();
}

/** A window that can cover the page, to show the wallpaper stopping underneath it. */
function startDemo(stage) {
  const demo = $('demo');
  const toggle = $('demo-toggle');
  const frames = $('demo-frames');
  const hint = $('demo-hint');
  let maximized = false;
  let before = stage?.drawn ?? 0;

  setInterval(() => {
    const now = stage?.drawn ?? 0;
    frames.textContent = String(now - before);
    before = now;
  }, 1000);

  const apply = () => {
    demo.classList.toggle('is-max', maximized);
    document.documentElement.classList.toggle('is-covered', maximized);
    toggle.textContent = maximized ? 'Restore' : 'Maximize';
    toggle.setAttribute('aria-pressed', String(maximized));
    hint.textContent = maximized
      ? 'This window covers the whole page, so the wallpaper behind it has stopped. Nothing is being drawn. Press Restore, or Escape, to bring it back.'
      : 'This window is small, so the wallpaper behind the page keeps running.';
    if (stage) {
      stage.covered = maximized;
      stage.sync();
    }
  };
  const set = (value) => {
    maximized = value;
    if (document.startViewTransition && !reducedMotion) document.startViewTransition(apply);
    else apply();
  };
  toggle.addEventListener('click', () => set(!maximized));
  addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && maximized) set(false);
  });
}

main();
