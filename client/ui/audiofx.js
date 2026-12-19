// Sound Enhancer: an optional Web Audio chain per deck. Nothing is built until an enhancer is switched on;
// after that, "Off" routes each deck straight to the speakers (a media element can't leave Web Audio again).
const BANDS = [60, 150, 400, 1000, 2400, 15000];
const FLAT = [0, 0, 0, 0, 0, 0];
export const PRESETS = {
  off: {},
  clarity: { eq: [0, -1, 0, 1, 2, 3] },
  bass: { bass: 6, eq: [3, 1, 0, 0, 0, 0] },
  vocal: { eq: [-2, -1, -1, 2, 3, 1] },
  spatial: { spatial: 60 },
  night: { normalize: 'night', bass: -2 },
  custom: {},
};
const DEFAULTS = { preset: 'off', spatial: false, spatialAmount: 50, bass: false, bassDb: 4, normalize: false, crossfeed: false, eq: FLAT };

export function loadFx() {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem('fx') || '{}') };
  } catch {
    return { ...DEFAULTS };
  }
}

export const fxActive = (s) => s.preset !== 'off' || s.spatial || s.bass || s.normalize || s.crossfeed;

// Resolved node parameters for a settings object: individual toggles stack on top of the preset.
function resolve(s) {
  const p = PRESETS[s.preset] || {};
  const eq = s.preset === 'custom' ? s.eq : p.eq || FLAT;
  const spatial = Math.max(p.spatial || 0, s.spatial ? s.spatialAmount : 0) / 100;
  const bass = (p.bass || 0) + (s.bass ? s.bassDb : 0);
  const normalize = p.normalize === 'night' ? 'night' : s.normalize ? 'normal' : 'off';
  return { eq, spatial, bass, normalize, crossfeed: s.crossfeed };
}

// Settings → Playback controls; every change is saved and applied at once (live preview).
export function renderFxSettings(container, { h, tx, settings, onChange }) {
  const s = settings;
  const save = () => {
    localStorage.setItem('fx', JSON.stringify(s));
    onChange(s);
    container.querySelector('.fx-eq').hidden = s.preset !== 'custom';
  };
  const toggle = (key, label) => {
    const input = h('input', { type: 'checkbox', role: 'switch', class: 'switch', id: `fx-${key}` });
    input.checked = s[key];
    input.addEventListener('change', () => { s[key] = input.checked; save(); });
    return h('div', { class: 'switch-row' }, h('label', { for: `fx-${key}` }, label), input);
  };
  const slider = (key, label, min, max, unit) => {
    const out = h('output', { for: `fx-${key}` }, `${s[key]}${unit}`);
    const input = h('input', { type: 'range', class: 'slider fx-slider', id: `fx-${key}`, min: String(min), max: String(max), step: '1', value: String(s[key]) });
    input.addEventListener('input', () => { s[key] = Number(input.value); out.textContent = `${s[key]}${unit}`; save(); });
    return h('div', { class: 'fx-slider-row' }, h('label', { for: `fx-${key}` }, label), input, out);
  };
  const preset = h('select', { id: 'fx-preset', class: 'select' }, Object.keys(PRESETS).map((k) => h('option', { value: k }, tx(`fx_${k}`))));
  preset.value = s.preset;
  preset.addEventListener('change', () => { s.preset = preset.value; save(); });
  const eq = h('div', { class: 'fx-eq', hidden: s.preset !== 'custom' }, BANDS.map((f, i) => {
    const label = f >= 1000 ? `${f / 1000}k` : String(f);
    const input = h('input', { type: 'range', class: 'slider fx-band', min: '-12', max: '12', step: '1', value: String(s.eq[i]), 'aria-label': tx('fxBand', { band: `${label} Hz` }) });
    input.addEventListener('input', () => { s.eq = s.eq.map((v, j) => (j === i ? Number(input.value) : v)); save(); });
    return h('div', { class: 'fx-band-col' }, input, h('span', {}, label));
  }));
  container.replaceChildren(
    h('div', { class: 'switch-row' }, h('label', { for: 'fx-preset' }, tx('fxPreset')), preset),
    eq,
    toggle('spatial', tx('fxSpatial')),
    slider('spatialAmount', tx('fxSpatialAmount'), 0, 100, '%'),
    toggle('bass', tx('fxBass')),
    slider('bassDb', tx('fxBassAmount'), 0, 9, ' dB'),
    toggle('normalize', tx('fxNormalize')),
    toggle('crossfeed', tx('fxCrossfeed')),
    h('p', { class: 'hint' }, tx('fxHint')));
}

export function createAudioFx(decks) {
  let ctx = null;
  const chains = new Map();

  function build(deck) {
    const src = ctx.createMediaElementSource(deck);
    // Mono uploads are upmixed so the stereo stages below always see two channels.
    const stereo = new GainNode(ctx, { channelCount: 2, channelCountMode: 'explicit', channelInterpretation: 'speakers' });
    const bass = new BiquadFilterNode(ctx, { type: 'lowshelf', frequency: 100 });
    const eq = BANDS.map((frequency, i) => new BiquadFilterNode(ctx, {
      type: i === 0 ? 'lowshelf' : i === BANDS.length - 1 ? 'highshelf' : 'peaking', frequency, Q: 1,
    }));

    // Spatial: mid/side matrix; widening scales the side signal.
    const split = ctx.createChannelSplitter(2);
    const merge = ctx.createChannelMerger(2);
    const mid = new GainNode(ctx);
    const side = new GainNode(ctx);
    const sideInvert = new GainNode(ctx, { gain: -1 });
    split.connect(new GainNode(ctx, { gain: 0.5 }), 0).connect(mid);
    split.connect(new GainNode(ctx, { gain: 0.5 }), 1).connect(mid);
    split.connect(new GainNode(ctx, { gain: 0.5 }), 0).connect(side);
    split.connect(new GainNode(ctx, { gain: -0.5 }), 1).connect(side);
    mid.connect(merge, 0, 0);
    mid.connect(merge, 0, 1);
    side.connect(merge, 0, 0);
    side.connect(sideInvert).connect(merge, 0, 1);

    // Headphone crossfeed: each ear also hears a low-passed, quieter copy of the other channel.
    const xSplit = ctx.createChannelSplitter(2);
    const xMerge = ctx.createChannelMerger(2);
    const directL = new GainNode(ctx);
    const directR = new GainNode(ctx);
    const crossL = new GainNode(ctx, { gain: 0 });
    const crossR = new GainNode(ctx, { gain: 0 });
    xSplit.connect(directL, 0).connect(xMerge, 0, 0);
    xSplit.connect(directR, 1).connect(xMerge, 0, 1);
    xSplit.connect(new BiquadFilterNode(ctx, { type: 'lowpass', frequency: 700 }), 0).connect(crossL).connect(xMerge, 0, 1);
    xSplit.connect(new BiquadFilterNode(ctx, { type: 'lowpass', frequency: 700 }), 1).connect(crossR).connect(xMerge, 0, 0);

    const comp = new DynamicsCompressorNode(ctx);
    const makeup = new GainNode(ctx);
    // Final limiter just under 0 dBFS so boosts never clip.
    const limiter = new DynamicsCompressorNode(ctx, { threshold: -1, knee: 0, ratio: 20, attack: 0.002, release: 0.1 });
    // The user's volume (and crossfade/sleep fades) is applied last, so the compressor always sees full-scale audio.
    const out = new GainNode(ctx, { gain: deck.volume });

    src.connect(stereo).connect(bass);
    let node = bass;
    for (const band of eq) node = node.connect(band);
    node.connect(split);
    merge.connect(xSplit);
    xMerge.connect(comp).connect(makeup).connect(limiter).connect(out);
    return { src, stereo, bass, eq, side, directL, directR, crossL, crossR, comp, makeup, limiter, out, level: deck.volume, routed: null };
  }

  // Ramps instead of jumps so changing a setting mid-song doesn't click.
  const ramp = (param, value) => param.setTargetAtTime(value, ctx.currentTime, 0.03);

  function route(chain, on) {
    if (chain.routed === on) return;
    chain.src.disconnect();
    chain.out.disconnect();
    const deck = [...chains.entries()].find(([, c]) => c === chain)[0];
    if (on) {
      chain.src.connect(chain.stereo);
      chain.out.connect(ctx.destination);
      chain.out.gain.value = chain.level;
      deck.volume = 1;
    } else {
      chain.src.connect(ctx.destination);
      deck.volume = chain.level;
    }
    chain.routed = on;
  }

  function apply(settings) {
    const on = fxActive(settings);
    if (!on && !ctx) return;
    if (!ctx) ctx = new AudioContext();
    if (ctx.state === 'suspended') ctx.resume();
    const r = resolve(settings);
    for (const deck of decks) {
      if (!chains.has(deck)) chains.set(deck, build(deck));
      const c = chains.get(deck);
      route(c, on);
      if (!on) continue;
      ramp(c.bass.gain, r.bass);
      c.eq.forEach((band, i) => ramp(band.gain, r.eq[i]));
      ramp(c.side.gain, 1 + r.spatial);
      const cross = r.crossfeed ? 0.355 : 0;
      ramp(c.crossL.gain, cross);
      ramp(c.crossR.gain, cross);
      ramp(c.directL.gain, 1 / (1 + cross));
      ramp(c.directR.gain, 1 / (1 + cross));
      // Night evens out loud and quiet parts without making the result louder.
      const comp = { off: [0, 1, 1], normal: [-24, 3, 1.6], night: [-36, 8, 1.2] }[r.normalize];
      ramp(c.comp.threshold, comp[0]);
      ramp(c.comp.ratio, comp[1]);
      ramp(c.makeup.gain, comp[2]);
    }
  }

  // Sets a deck's playback level: on the element normally, on the chain's output gain while enhanced.
  function setLevel(deck, value) {
    const chain = chains.get(deck);
    if (chain) chain.level = value;
    if (chain?.routed) chain.out.gain.value = value;
    else deck.volume = value;
  }

  return {
    apply,
    setLevel,
    // The context may start suspended if it was created before any user gesture.
    resume: () => ctx?.state === 'suspended' && ctx.resume(),
  };
}
