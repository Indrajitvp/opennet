// Campus map glue: runs inside the app WebView, talks to Rust over the Dioxus
// eval channel. MapLibre is loaded beforehand from the bundled UMD build.
//
// JS -> Rust:  {kind: "ready"} | {kind: "fix", lat, lon, accuracy, simulated} | {kind: "error", message}
//              | {kind: "select", id, name, class, levels, height, about}   (tap on a zone, or a tour stop; all null
//                for empty map; class/levels/height/about from the map data or null; not while source is "sim")
//              | {kind: "tour", state: "available", total}   (once, after "ready": the map has `total` landmark stops)
//              | {kind: "tour", state: "step", index, total} | {kind: "tour", state: "end"}
// Rust -> JS:  window.opennetMap.highlight(zoneId) / .flyToZone(zoneId) / .setFriends([{name, zone, ago?}])
//               .recenter() / .resetView() / .stop() / .setTheme()
//               .tourStops() -> [{id, name}] / .tourStart() / .tourNext() / .tourPrev() / .tourStop()
//               .setSource("gps" | "sim") / .simFix(lat, lon, accuracy, move)
// Colours come from the app's --c-* CSS variables (read from .ui-theme); the
// cartographic accents (trees, water, pitches) live here in a light and a dark set.
window.opennetMap = (() => {
  const EMPTY = { type: "FeatureCollection", features: [] };
  const FONT = "Noto Sans Medium";
  let map = null;
  let buildings3d = null;
  let selectedId = null;
  let watchId = null;
  let send = () => {};
  let friendMarkers = [];
  let centroids = {};
  let zoneInfo = {}; // id -> {name, bbox}
  let zoneProps = {}; // id -> {class, levels, height, about}, what the info card needs
  let tourList = []; // landmark stops: [{id, name, at: [lon, lat]}] in walking order
  let tour = null; // {i} while the guided tour runs
  let campusBounds = null;
  let me = null;
  let source = "gps"; // "gps": real geolocation watch; "sim": fixes come from simFix()
  let theme = null;
  let cleanup = [];
  let lastFriends = [];

  const reduced = () => !!(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  const dur = (ms) => (reduced() ? 0 : ms);

  // Average of the outer ring's vertices; good enough to anchor a friend marker.
  function centroid(geom) {
    const ring = geom.type === "Polygon" ? geom.coordinates[0] : geom.coordinates[0][0];
    const pts = ring.slice(0, -1);
    const s = pts.reduce((a, p) => [a[0] + p[0], a[1] + p[1]], [0, 0]);
    return [s[0] / pts.length, s[1] / pts.length];
  }

  // The map boundary (tools/data/map-boundary.geojson) when present, else the campus.
  function bounds(geo) {
    const b = [180, 90, -180, -90];
    const kind = geo.features.some((f) => f.properties.kind === "boundary") ? "boundary" : "campus";
    for (const f of geo.features) {
      if (f.properties.kind !== kind) continue;
      for (const [x, y] of f.geometry.coordinates[0]) {
        b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y);
        b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y);
      }
    }
    return [[b[0], b[1]], [b[2], b[3]]];
  }

  // Glyphs are embedded (no font server offline). Only the Latin range 0-255 is
  // bundled; any other range gets an empty, valid PBF.
  function registerGlyphs(glyphsB64) {
    if (window.__onmGlyphs) return;
    const bin = atob(glyphsB64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    maplibregl.addProtocol("onm", async (params) => {
      const latin = params.url.endsWith("/0-255.pbf");
      return { data: latin ? bytes.buffer.slice(0) : new ArrayBuffer(0) };
    });
    window.__onmGlyphs = true;
  }

  // Pixel radius at zoom 22 for a circle of `metres`, so it scales with the map.
  // MapLibre uses 512 px tiles: metres/pixel = 40075016.686 * cos(lat) / (512 * 2^z).
  function metresAtZ22(metres, lat) {
    return metres / ((40075016.686 * Math.cos((lat * Math.PI) / 180)) / (512 * 2 ** 22));
  }

  function setMe(lat, lon, acc) {
    me = [lon, lat];
    const src = map && map.getSource("me");
    if (!src) return;
    src.setData({
      type: "Feature",
      properties: { acc_px: metresAtZ22(acc, lat) },
      geometry: { type: "Point", coordinates: [lon, lat] },
    });
  }

  // ---- Theme -------------------------------------------------------------
  const DEFAULTS = {
    light: { bg: "#E3EED4", surface: "#F8FBF2", surface_alt: "#D3E1CC", primary: "#375534", on_primary: "#F8FBF2",
             text: "#0F2A1D", text_secondary: "#375534", text_muted: "#4A6650", border: "#AEC3B0",
             success: "#4F7F58", info: "#4F7A7A" },
    dark: { bg: "#051F20", surface: "#0B2B26", surface_alt: "#163832", primary: "#8EB69B", on_primary: "#051F20",
            text: "#DAF1DE", text_secondary: "#A9CBB3", text_muted: "#86A892", border: "#235347",
            success: "#8EB69B", info: "#7FB0AE" },
  };
  // Cartographic accents: a near-realistic campus seen from above (Dec 2026
  // survey). Roofs follow each building's `roof` material in the map data;
  // ground follows area class / `surface`. The night palette is derived from
  // the day one (nightOf), with lit windows.
  // tree: one entry per tree variant, [shadow, dark, mid, light] (top view).
  const ACCENT = {
    lawn: "#94a05c", lawnPatch: "#7fa04a", lawnDry: "#b0a86e", lawnFleck: "#c8b48a",
    park: "#7fa04a", parkPatch: "#6d9440", parkDry: "#93a85a",
    canopy: "#2f5b2a", crown1: "#244a20", crown2: "#3e6e33", crown3: "#5c8a3f",
    pitch: "#4e7a35", pitchStripe: "#47702f", pitchLine: "rgba(255,255,255,0.8)",
    water: "#2e3b33", waterMark: "#3d4b41", waterEdge: "#5b6b3a",
    path: "#c9c5bc", pathEdge: "#aaa69d", asph: "#4a4a4a", asphEdge: "#3a3a3a",
    paved: "#c9c5bc", pavedEdge: "#b1ada4",
    laterite: "#b5653a", lateriteDry: "#c08a5a", lateriteRut: "#9c5530",
    farm: "#8f9a55", farmMark: "#7c8848", bare: "#c8b48a", bareMark: "#a99470", shrub: "#5d6e3a",
    court: "#5f7f6a", courtAlt: "#b5653a", track: "#c4553a", trackLine: "rgba(255,255,255,0.7)",
    hedge: "#3f6e33", bloom: "#d8b24a",
    constr: "#a08c6a", treeShadow: "#1a2a12", treeShadowOp: 0.35,
    wall: "#e3dfd5", wallLine: "#cdc8bd", window: "#5d6a70", windowLit: "#5d6a70", sill: "#f2efe8",
    stone: "#cfc8b8", stage: "#9a6b4e", column: "#bdb5a3", edge: "#5c5a55", fence: "#8d877c",
    bridge: "#3d7fd1", bridgeEdge: "#2c5f9e",
    // Roof materials (key = `roof` in the map data, lower-cased in pattern ids).
    roof: {
      CONC: "#a9a7a0", SKY: "#e9e8e3", TILE: "#a4502f", TILEAGED: "#8a5a44", MAROON: "#6e3b2e",
      BLUE: "#3d7fd1", LBLUE: "#8db6e0", WMETAL: "#dadad6", SOLAR: "#1f2a44", TAN: "#c9b48e",
      WHITE: "#e6e5e0", GREYBLUE: "#7d8ea0", RED: "#9b3b2f", BLUEWHITE: "#3d7fd1",
    },
    stain: "#6e6c66", tank: "#2b2b2a", stairHead: "#c4c2bb", solarLine: "#3a4a6a",
    // Roof extras: skylights / light wells / domes / temple tower.
    extra: { sky: "#e9e8e3", well: "#3d3c38", white: "#efeee9", grey: "#8e8f8f", navy: "#1f2f5a", tower: "#ecebe4" },
    tree: [
      ["rgba(15,30,10,0.38)", "#26491f", "#33602a", "#4f7f3a"],   // rain tree, broad
      ["rgba(15,30,10,0.38)", "#2f5b2a", "#3e6e33", "#5c8a3f"],   // neem, clustered
      ["rgba(15,30,10,0.38)", "#3a5f27", "#4c7631", "#6d9445"],   // small
      ["rgba(30,15,10,0.38)", "#7a2f1c", "#a3442a", "#c8653e"],   // gulmohar in flower
      ["rgba(15,30,10,0.38)", "#4a6a2a", "#5f8236", "#88a85a"],   // palm
    ],
  };
  // Night: every day colour pulled towards a deep blue-black; windows lit.
  const NIGHT = "#08131c";
  const NIGHT_OVERRIDES = { windowLit: "#ffcc6a", pitchLine: "rgba(220,230,210,0.35)", trackLine: "rgba(230,230,230,0.3)",
                            treeShadow: "#000000", treeShadowOp: 0.45 };
  let nightCache = null;
  function nightOf(v) {
    if (typeof v === "string") {
      if (v[0] === "#") return mix(v, NIGHT, 0.62);
      const c = parseColor(v);
      return c && c[0] + c[1] + c[2] < 120 ? "rgba(0,0,0,0.5)" : v; // shadows darker, light marks kept
    }
    if (Array.isArray(v)) return v.map(nightOf);
    if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, nightOf(x)]));
    return v;
  }
  function accent(dark) {
    if (!dark) return ACCENT;
    if (!nightCache) nightCache = { ...nightOf(ACCENT), ...NIGHT_OVERRIDES };
    return nightCache;
  }

  function parseColor(c) {
    c = String(c || "").trim();
    let m = /^#([0-9a-f]{3,8})$/i.exec(c);
    if (m) {
      let h = m[1];
      if (h.length < 6) h = [...h].map((x) => x + x).join("");
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16),
              h.length >= 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1];
    }
    m = /^rgba?\(([^)]+)\)$/i.exec(c);
    if (m) {
      const p = m[1].split(/[\s,\/]+/).filter(Boolean).map(parseFloat);
      if (p.length >= 3 && p.every((x) => !Number.isNaN(x))) return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
    }
    return null;
  }
  const rgba = (r, g, b, a = 1) => `rgba(${Math.round(r)},${Math.round(g)},${Math.round(b)},${+a.toFixed(3)})`;
  const mix = (a, b, t) => {
    const x = parseColor(a), y = parseColor(b);
    return rgba(x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t);
  };
  const alpha = (c, a) => { const x = parseColor(c); return rgba(x[0], x[1], x[2], a); };
  const luminance = (c) => {
    const [r, g, b] = parseColor(c).slice(0, 3).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };

  function themeElement() {
    return (document.querySelector && document.querySelector(".ui-theme")) || document.documentElement;
  }

  // Raw --c-* values, with the Sage defaults for anything missing.
  function readVars() {
    let vars = {}, preferDark = false;
    try {
      preferDark = !!(window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
      const el = themeElement();
      const cs = getComputedStyle(el);
      for (const k of Object.keys(DEFAULTS.light)) {
        const v = cs.getPropertyValue("--c-" + k.replace(/_/g, "-")).trim() || cs.getPropertyValue("--c-" + k).trim();
        if (parseColor(v)) vars[k] = v;
      }
    } catch (_) { /* no DOM (style validation): defaults */ }
    const fallback = DEFAULTS[(vars.bg ? luminance(vars.bg) < 0.4 : preferDark) ? "dark" : "light"];
    return { ...fallback, ...vars };
  }

  // Vars plus everything derived from them for the map.
  function readTheme() {
    const v = readVars();
    const dark = luminance(v.bg) < 0.4;
    const a = accent(dark);
    const t = { ...v, dark, a };
    t.land = v.bg;
    t.campus = mix(v.bg, v.surface_alt, dark ? 0.55 : 0.4);
    t.areaOther = mix(a.lawn, a.paved, 0.45);
    t.paved = a.paved;
    t.halo = alpha(v.surface, 0.9);
    // Internal roads: asphalt; footpaths: concrete paving; tracks: red earth.
    t.roadFill = a.asph;
    t.roadPath = a.path;
    t.roadCase = a.pathEdge;
    // NH83: darker asphalt with white lane dashes.
    t.roadMajor = dark ? "#121516" : "#3c3c3e";
    t.roadMajorCase = dark ? "#0a0c0d" : "#2e2e30";
    t.wall = a.fence;
    return t;
  }

  // Canvas patterns for the textured areas and roofs; redrawn (updateImage) on theme change.
  function patterns(t) {
    const a = t.a;
    // Deterministic pseudo-random numbers, so a pattern is the same every time.
    const rng = (seed) => () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    const blob = (g, x, y, rx, ry, col) => { g.fillStyle = col; g.beginPath(); g.ellipse(x, y, rx, ry, 0, 0, 7); g.fill(); };
    // An irregular stain: a few small overlapping ellipses rather than one disc.
    const stain = (g, r, x, y, size, col) => { for (let k = 0; k < 4; k++)
      blob(g, x + (r() - 0.5) * size, y + (r() - 0.5) * size * 0.7, size * (0.25 + r() * 0.3), size * (0.18 + r() * 0.22), col); };
    // Patchy ground: irregular blotches of two tones plus small flecks.
    const patchy = (base, patch, dry, fleck, size, seed) => ({ bg: base, size, draw: (g) => {
      const r = rng(seed);
      for (let i = 0; i < 10; i++) stain(g, r, r() * size, r() * size, 8 + r() * 12, alpha(i % 2 ? patch : dry, 0.3));
      if (fleck) for (let i = 0; i < 14; i++) { g.fillStyle = alpha(fleck, 0.7); g.fillRect(r() * size, r() * size, 1.2, 1.2); }
    } });
    const tiles = (base) => ({ bg: base, draw: (g) => {
      g.fillStyle = alpha(a.edge, t.dark ? 0.5 : 0.3);
      for (let y = 3; y < 32; y += 4) {
        g.fillRect(0, y, 32, 0.8);
        for (let x = (y % 8 === 3 ? 0 : 4); x < 32; x += 8) g.fillRect(x, y - 3, 0.8, 3);
      }
      const r = rng(7); for (let i = 0; i < 4; i++) blob(g, r() * 32, r() * 32, 3 + r() * 4, 2 + r() * 3, alpha(a.edge, 0.12));
    } });
    const sheet = (base, light = 0.14) => ({ bg: base, draw: (g) => {   // corrugated metal
      for (let x = 0; x < 32; x += 3) { g.fillStyle = alpha("#ffffff", light); g.fillRect(x, 0, 1, 32);
        g.fillStyle = alpha("#000000", 0.1); g.fillRect(x + 1.5, 0, 0.8, 32); }
    } });
    const flat = (base, seed) => ({ bg: base, size: 64, draw: (g) => {    // painted / RCC flat roof
      const r = rng(seed);
      for (let i = 0; i < 5; i++) stain(g, r, r() * 64, r() * 64, 8 + r() * 10, alpha(a.stain, 0.08));
      g.fillStyle = alpha(a.edge, 0.15); g.fillRect(0, 31.5, 64, 0.8); g.fillRect(31.5, 0, 0.8, 64);
    } });
    const roofs = {
      // Weathered RCC: rain stains, a water tank and a stair head per tile.
      conc: { bg: a.roof.CONC, size: 64, draw: (g) => {
        const r = rng(3);
        for (let i = 0; i < 6; i++) stain(g, r, r() * 64, r() * 64, 8 + r() * 10, alpha(a.stain, 0.1));
        g.fillStyle = a.tank; g.beginPath(); g.arc(14, 48, 1.8, 0, 7); g.fill(); g.beginPath(); g.arc(18.5, 48, 1.8, 0, 7); g.fill();
        g.fillStyle = a.stairHead; g.fillRect(42, 10, 9, 7); g.fillStyle = alpha(a.edge, 0.5); g.fillRect(42, 16, 9, 1);
      } },
      sky: { bg: a.roof.SKY, draw: (g) => { g.fillStyle = alpha(a.edge, 0.15); for (let x = 0; x < 32; x += 8) g.fillRect(x, 0, 0.8, 32); } },
      tile: tiles(a.roof.TILE), tileaged: tiles(a.roof.TILEAGED), maroon: tiles(a.roof.MAROON),
      blue: sheet(a.roof.BLUE), lblue: sheet(a.roof.LBLUE), wmetal: sheet(a.roof.WMETAL, 0.25),
      red: sheet(a.roof.RED), greyblue: sheet(a.roof.GREYBLUE),
      bluewhite: { bg: a.roof.BLUEWHITE, draw: (g) => {
        g.fillStyle = a.roof.WMETAL; g.fillRect(0, 0, 32, 8); g.fillRect(0, 16, 32, 8);
        for (let x = 0; x < 32; x += 3) { g.fillStyle = alpha("#000000", 0.08); g.fillRect(x, 0, 0.8, 32); }
      } },
      // PV arrays: rows of navy panels with a grid, concrete showing between rows.
      solar: { bg: a.roof.CONC, draw: (g) => {
        for (let y = 2; y < 32; y += 8) {
          g.fillStyle = a.roof.SOLAR; g.fillRect(1, y, 30, 5);
          g.fillStyle = a.solarLine; for (let x = 1; x < 31; x += 5) g.fillRect(x, y, 0.6, 5); g.fillRect(1, y + 2.4, 30, 0.4);
        }
      } },
      tan: flat(a.roof.TAN, 5), white: flat(a.roof.WHITE, 9),
    };
    const out = {
      "p-lawn": patchy(a.lawn, a.lawnPatch, a.lawnDry, a.lawnFleck, 64, 11),
      "p-grass": patchy(a.park, a.parkPatch, a.parkDry, null, 48, 13),
      // Walls: windows in two rows (lit at night on some), a pale sill under each.
      "p-wall": { bg: a.wall, draw: (g) => {
        g.fillStyle = a.wallLine; g.fillRect(0, 31, 32, 1);
        for (const [x, y, k] of [[6, 7, 0], [21, 7, 1], [6, 20, 2], [21, 20, 3]]) {
          g.fillStyle = t.dark && k % 3 !== 1 ? a.windowLit : a.window;
          g.fillRect(x, y, 5, 6);
          g.fillStyle = a.sill; g.fillRect(x - 1, y + 6, 7, 1.2);
        } } },
      // Canopy seen from above: overlapping crowns, shaded bottom-right, lit top-left.
      "p-trees": { bg: a.canopy, draw: (g) => {
        for (const [x, y, r] of [[7, 7, 7], [23, 5, 6], [16, 18, 7.5], [3, 25, 6], [28, 24, 6.5], [-4, 7, 7], [16, -3, 5], [16, 34, 5]]) {
          g.fillStyle = a.crown1; g.beginPath(); g.arc(x + 1, y + 1.2, r, 0, 7); g.fill();
          g.fillStyle = a.crown2; g.beginPath(); g.arc(x, y, r - 0.8, 0, 7); g.fill();
          g.fillStyle = a.crown3; g.beginPath(); g.arc(x - r * 0.3, y - r * 0.3, r * 0.42, 0, 7); g.fill();
        } } },
      "p-pitch": { bg: a.pitch, draw: (g) => { g.fillStyle = a.pitchStripe; g.fillRect(0, 0, 16, 32); } },
      "p-water": { bg: a.water, draw: (g) => { g.strokeStyle = a.waterMark; g.lineWidth = 1; g.lineCap = "round";
        for (const [x, y] of [[3, 7], [17, 15], [6, 25], [22, 28]]) { g.beginPath(); g.moveTo(x, y);
          g.quadraticCurveTo(x + 2.5, y - 1.5, x + 5, y); g.quadraticCurveTo(x + 7.5, y + 1.5, x + 10, y); g.stroke(); } } },
      // Paddy: olive plots with bunds.
      "p-farm": { bg: a.farm, draw: (g) => { g.fillStyle = a.farmMark; g.fillRect(0, 0, 32, 1.5); g.fillRect(0, 0, 1.5, 32);
        g.fillStyle = alpha(a.farmMark, 0.5); for (let y = 5; y < 32; y += 4) g.fillRect(2, y, 30, 0.7); } },
      "p-parking": { bg: a.paved, draw: (g) => { g.fillStyle = alpha("#ffffff", 0.7);
        for (let x = 2; x < 32; x += 8) g.fillRect(x, 4, 0.8, 10); } },
      "p-construction": { bg: a.bare, draw: (g) => { g.strokeStyle = a.constr; g.lineWidth = 2.5;
        for (let i = -32; i < 32; i += 10) { g.beginPath(); g.moveTo(i, 32); g.lineTo(i + 32, 0); g.stroke(); } } },
      // Dry scrub: sandy ground with sparse shrubs.
      "p-bare": { bg: a.bare, draw: (g) => { const r = rng(17);
        for (let i = 0; i < 6; i++) { g.fillStyle = a.bareMark; g.fillRect(r() * 32, r() * 32, 1.5, 1.5); }
        for (let i = 0; i < 3; i++) blob(g, r() * 32, r() * 32, 1.8, 1.6, alpha(a.shrub, 0.8)); } },
      // Red laterite earth: dry patches and ruts.
      "p-laterite": { bg: a.laterite, size: 64, draw: (g) => { const r = rng(23);
        for (let i = 0; i < 9; i++) stain(g, r, r() * 64, r() * 64, 10 + r() * 12, alpha(a.lateriteDry, 0.28));
        g.strokeStyle = alpha(a.lateriteRut, 0.5); g.lineWidth = 0.8;
        for (let i = 0; i < 3; i++) { const y = r() * 64; g.beginPath(); g.moveTo(0, y); g.bezierCurveTo(20, y - 4, 44, y + 4, 64, y); g.stroke(); } } },
      // Ornamental garden: red earth with circular hedge / flower-bed rosettes.
      "p-garden": { bg: a.laterite, draw: (g) => {
        g.strokeStyle = a.hedge; g.lineWidth = 2; g.beginPath(); g.arc(16, 16, 9, 0, 7); g.stroke();
        blob(g, 16, 16, 4, 4, a.bloom); blob(g, 16, 16, 1.6, 1.6, a.hedge); } },
      // Synthetic track: orange-red with lane lines.
      "p-track": { bg: a.track, draw: (g) => { g.fillStyle = a.trackLine; for (let y = 3; y < 32; y += 6) g.fillRect(0, y, 32, 0.6); } },
    };
    for (const [k, v] of Object.entries(roofs)) out[`p-roof-${k}`] = v;
    return out;
  }

  function patternCanvas(p) {
    const s = p.size || 32; // css px, drawn at pixelRatio 2
    const c = document.createElement("canvas");
    c.width = c.height = s * 2;
    const g = c.getContext("2d");
    g.scale(2, 2);
    g.fillStyle = p.bg; g.fillRect(0, 0, s, s);
    p.draw(g);
    return c;
  }

  function drawPattern(p) {
    const c = patternCanvas(p);
    return c.getContext("2d").getImageData(0, 0, c.width, c.height);
  }

  function addPattern(m, id) {
    const p = patterns(theme || readTheme())[id];
    if (!p || m.hasImage(id)) return;
    m.addImage(id, drawPattern(p), { pixelRatio: 2 });
  }

  // Tree crowns seen from above, one image per variant (ACCENT tree[i]),
  // placed by the "trees" layer as "tree-<i>". Each casts a shadow down-right
  // (sun in the north-west, like the buildings). Shapes: 0 round (rain tree),
  // 1 clustered (neem), 2 small round, 3 broad (gulmohar in flower), 4 palm.
  const TREE_VARIANTS = 5;
  function treeImage(t, i) {
    const [sh, c1, c2, c3] = t.a.tree[i];
    const c = document.createElement("canvas"); c.width = c.height = 96;
    const g = c.getContext("2d");
    const disc = (x, y, r, col) => { g.fillStyle = col; g.beginPath(); g.arc(x, y, r, 0, 7); g.fill(); };
    const crown = (parts) => {
      // shadow first (offset), then dark rim, mid body, lit top-left
      for (const [x, y, r] of parts) { g.fillStyle = sh; g.beginPath(); g.ellipse(x + 9, y + 11, r * 1.02, r * 0.9, 0, 0, 7); g.fill(); }
      for (const [x, y, r] of parts) disc(x, y, r, c1);
      for (const [x, y, r] of parts) disc(x - r * 0.12, y - r * 0.12, r * 0.82, c2);
      for (const [x, y, r] of parts) disc(x - r * 0.35, y - r * 0.38, r * 0.36, c3);
    };
    if (i === 1) crown([[38, 46, 17], [56, 40, 15], [48, 58, 15], [42, 34, 12]]);
    else if (i === 2) crown([[44, 44, 19]]);
    else if (i === 3) crown([[36, 42, 16], [54, 40, 17], [45, 55, 16], [46, 32, 13]]);
    else if (i === 4) {
      // palm: a shadow, then fronds radiating from the centre
      g.fillStyle = sh; g.beginPath(); g.arc(53, 55, 24, 0, 7); g.fill();
      for (let k = 0; k < 9; k++) {
        const ang = (k / 9) * Math.PI * 2, x = 44 + Math.cos(ang) * 22, y = 44 + Math.sin(ang) * 22;
        g.strokeStyle = k % 2 ? c1 : c2; g.lineWidth = 8; g.lineCap = "round";
        g.beginPath(); g.moveTo(44, 44); g.quadraticCurveTo((44 + x) / 2 + 4, (44 + y) / 2 - 4, x, y); g.stroke();
      }
      disc(44, 44, 7, c3);
    } else crown([[44, 44, 26]]);
    return g.getImageData(0, 0, 96, 96);
  }
  function addTreeIcon(m, id) {
    const i = Number(String(id).slice(5));
    if (!(i >= 0 && i < TREE_VARIANTS) || m.hasImage(id)) return;
    m.addImage(id, treeImage(theme || readTheme(), i), { pixelRatio: 2 });
  }

  // CSS for the DOM bits (friend avatars, attribution), driven by the --c-* vars.
  const CSS = `
.onm-bub{cursor:pointer;user-select:none;-webkit-user-select:none;
  font-family:Urbanist,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
/* MapLibre moves the marker element with transform: animate the inside only. */
.onm-in{display:flex;flex-direction:column;align-items:center;animation:onm-pop .45s cubic-bezier(.05,.7,.1,1) both}
.onm-card{position:relative;display:flex;align-items:center;gap:6px;max-width:180px;padding:4px 10px 4px 4px;border-radius:14px;
  background:var(--c-surface);color:var(--c-text);box-shadow:0 8px 18px -8px rgba(0,0,0,.5),0 0 0 1px var(--c-border)}
.onm-card::after{content:"";position:absolute;left:50%;bottom:-4px;width:9px;height:9px;margin-left:-4.5px;
  background:var(--c-surface);transform:rotate(45deg);border-radius:2px;box-shadow:1px 1px 0 0 var(--c-border)}
.onm-avs{display:flex;flex:none}
.onm-av{width:24px;height:24px;border-radius:50%;display:flex;align-items:center;justify-content:center;color:#fff;
  font-weight:800;font-size:11px;border:2px solid var(--c-surface);box-sizing:border-box}
.onm-av+.onm-av{margin-left:-9px}
.onm-txt{min-width:0;line-height:1.2}
.onm-txt b{display:block;font-size:11.5px;font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.onm-sub{display:flex;font-size:10px;color:var(--c-text-muted);white-space:nowrap}
.onm-sub i{font-style:normal;min-width:0;overflow:hidden;text-overflow:ellipsis}
.onm-sub em{font-style:normal;flex:none}
.onm-dot{width:8px;height:8px;margin-top:7px;border-radius:50%;border:2px solid var(--c-surface);box-shadow:0 1px 4px rgba(0,0,0,.35)}
.onm-bub:active .onm-card{transform:scale(.97)}
@keyframes onm-pop{from{opacity:0;transform:translateY(8px) scale(.92)}}
@media (prefers-reduced-motion:reduce){.onm-in{animation:none}}
.maplibregl-ctrl-attrib.maplibregl-compact{background:var(--c-surface);color:var(--c-text-muted);border-radius:12px;
  margin:0 0 8px 8px;box-shadow:0 1px 4px rgba(0,0,0,.18);min-height:24px}
.maplibregl-ctrl-attrib.maplibregl-compact-show{padding:2px 28px 2px 8px}
.maplibregl-ctrl-attrib a{color:var(--c-text-secondary)}
.maplibregl-ctrl-attrib-button{background-color:transparent;border-radius:12px}
.maplibregl-ctrl-bottom-left{z-index:2}
.maplibregl-canvas{outline:none}`;
  function injectCss() {
    if (document.getElementById("onm-style")) return;
    const el = document.createElement("style");
    el.id = "onm-style";
    el.textContent = CSS;
    document.head.appendChild(el);
  }

  const COURT = ["tennis", "basketball", "volleyball", "badminton", "table_tennis"];
  const roadIs = (...c) => ["all", ["==", ["get", "kind"], "road"], ["in", ["get", "class"], ["literal", c]]];
  const zw = (a, b) => ["interpolate", ["exponential", 1.6], ["zoom"], 15, a, 19, b];
  // Widths in real metres: MapLibre's line-width is pixels, and a pixel is
  // MPP15 m at zoom 15 here (lat 10.73, 512-px tiles), halving per zoom level.
  const MPP15 = 2.347;
  const ROAD_M = { major: 12, minor: 6, track: 4, path: 2.5, bridge: 3.5 };
  const px = (m, z, minPx) => Math.max(minPx, (m / MPP15) * 2 ** (z - 15));
  // Per-class metre width; zoom stays the outermost expression (MapLibre rule).
  // A ground offset of (east, south) metres, in screen pixels at every zoom.
  const shadowBy = (e, s) => ["interpolate", ["exponential", 2], ["zoom"],
    15, ["literal", [px(e, 15, 0), px(s, 15, 0)]], 22, ["literal", [px(e, 22, 0), px(s, 22, 0)]]];
  const metresBy = (extra = 0, minPx = 0.8) => {
    const at = (z) => ["match", ["get", "class"],
      ...Object.entries(ROAD_M).flatMap(([c, m]) => [c, px(m + extra, z, minPx)]), px(5 + extra, z, minPx)];
    return ["interpolate", ["exponential", 2], ["zoom"], 15, at(15), 22, at(22)];
  };
  const ROAD_SORT = ["match", ["get", "class"], "major", 3, "minor", 2, "track", 1, 0];
  // Wall height in metres (`height` wins over levels × 3.5) and the roof slab on top.
  const BUILDING_H = ["coalesce", ["get", "height"], ["*", ["coalesce", ["get", "levels"], 1], 3.5]];
  const ROOF_M = 1;
  // Open-auditorium pieces drawn as plain stone, without walls/windows or a roof.
  const PLAIN = ["tier", "stage", "column"];
  // MapLibre samples a wall pattern unevenly along long walls (the windows break
  // into slivers), so buildings with a wall over LONG_WALL_M get plain walls.
  const LONG_WALL_M = 40;
  function markLongWalls(geo) {
    const kx = 111320 * Math.cos((10.73 * Math.PI) / 180), ky = 110574;
    for (const f of geo.features) {
      const p = f.properties, g = f.geometry;
      if (p.kind !== "building" || p.long_wall !== undefined) continue;
      const rings = g.type === "Polygon" ? g.coordinates : g.type === "MultiPolygon" ? g.coordinates.flat() : [];
      let longest = 0;
      for (const r of rings) for (let i = 0; i + 1 < r.length; i++) {
        longest = Math.max(longest, Math.hypot((r[i + 1][0] - r[i][0]) * kx, (r[i + 1][1] - r[i][1]) * ky));
      }
      p.long_wall = longest > LONG_WALL_M;
    }
  }
  function buildingTop(properties) {
    const wallHeight = Number(properties.height ?? ((properties.levels ?? 1) * 3.5));
    return wallHeight + (PLAIN.includes(properties.class) ? 0 : ROOF_M);
  }
  const WALLED = ["!", ["in", ["get", "class"], ["literal", PLAIN]]];

  // Roof extras from the survey properties, as small extrusions on top of the
  // roof slab (layer "roof-extras", colour key "ck" = <extra colour>-<tier>):
  //   roof_detail "skylight"  white canopy over the courtyard (inset of the footprint)
  //   roof_detail "lightwell" a 2x2 grid of dark light-well slots
  //   roof_detail "canopy-nw" white canopy at the west end
  //   roof_detail "tower"     temple vimana: stepped square tower
  //   dome [diameter_m, "white" | "grey" | "navy"]: stacked discs
  function roofExtras(geo) {
    const KX = 111320 * Math.cos((10.73 * Math.PI) / 180), KY = 110574;
    const out = [];
    const add = (ring, base, top, ck) => out.push({ type: "Feature", properties: { base, top, ck },
      geometry: { type: "Polygon", coordinates: [ring] } });
    const scaled = (ring, [cx, cy], k) => ring.map(([x, y]) => [cx + (x - cx) * k, cy + (y - cy) * k]);
    const square = ([cx, cy], m) => { const hx = m / 2 / KX, hy = m / 2 / KY;
      return [[cx - hx, cy - hy], [cx + hx, cy - hy], [cx + hx, cy + hy], [cx - hx, cy + hy], [cx - hx, cy - hy]]; };
    const disc = ([cx, cy], m) => { const r = []; for (let i = 0; i <= 24; i++) { const a = (i / 24) * 2 * Math.PI;
      r.push([cx + Math.cos(a) * m / 2 / KX, cy + Math.sin(a) * m / 2 / KY]); } return r; };
    for (const f of geo.features) {
      const p = f.properties, g = f.geometry;
      if (p.kind !== "building" || !(p.roof_detail || p.dome)) continue;
      const ring = g.type === "Polygon" ? g.coordinates[0] : g.coordinates.map((q) => q[0]).sort((u, v) => v.length - u.length)[0];
      const pts = ring.slice(0, -1);
      const c = [pts.reduce((s, q) => s + q[0], 0) / pts.length, pts.reduce((s, q) => s + q[1], 0) / pts.length];
      const xs = pts.map((q) => q[0]), ys = pts.map((q) => q[1]);
      const w = Math.max(...xs) - Math.min(...xs), h = Math.max(...ys) - Math.min(...ys);
      const roofTop = buildingTop(p);
      if (p.roof_detail === "skylight") add(scaled(ring, c, 0.42), roofTop, roofTop + 0.6, "sky-2");
      if (p.roof_detail === "lightwell") {
        for (const [dx, dy] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
          const at = [c[0] + dx * w * 0.2, c[1] + dy * h * 0.2];
          // The footprint shrunk about its centre, moved to the slot position.
          if (insideRing(at[0], at[1], ring)) add(scaled(ring, c, 0.14).map(([x, y]) => [x + at[0] - c[0], y + at[1] - c[1]]),
            roofTop, roofTop + 0.08, "well-0");
        }
      }
      if (p.roof_detail === "canopy-nw") add(scaled(ring, [Math.min(...xs) + w * 0.12, c[1]], 0.3), roofTop, roofTop + 1.2, "sky-3");
      if (p.roof_detail === "tower") {
        [[7, 3], [5.5, 3], [4, 3], [2.4, 2.5]].reduce((z, [m, dz], i) => { add(square(c, m), z, z + dz, `tower-${i}`); return z + dz; }, roofTop);
      }
      if (Array.isArray(p.dome)) {
        const [d, col] = p.dome, r = d / 2;
        const ck = ["white", "grey", "navy"].includes(col) ? col : "white";
        // Hemisphere approximated by 5 tiers: radius r*k at height r*sqrt(1-k^2).
        const ks = [1, 0.92, 0.78, 0.58, 0.32];
        ks.forEach((k, i) => {
          const z0 = roofTop + r * Math.sqrt(1 - k * k) * 0.85;
          const z1 = roofTop + r * Math.sqrt(1 - (ks[i + 1] || 0) ** 2) * 0.85;
          add(disc(c, d * k), z0, z1, `${ck}-${i}`);
        });
      }
    }
    return { type: "FeatureCollection", features: out };
  }

  function insideRing(x, y, ring) {
    let hit = false;
    for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
      const [xi, yi] = ring[i], [xj, yj] = ring[j];
      if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
    }
    return hit;
  }

  // Individual trees scattered (deterministically) inside the canopy areas,
  // about one per 10 m, so close-up views show trees rather than a flat fill.
  function treePoints(geo) {
    const out = [];
    const edge = geo.features.find((f) => f.properties.kind === "boundary");
    // No trees on buildings or on open ground (pitches, yards, parking, sites).
    const OPEN = ["pitch", "sports", "bare", "parking", "construction", "water", "paved", "farm"];
    const blockers = geo.features
      .filter((f) => f.geometry.type === "Polygon" &&
        (f.properties.kind === "building" || (f.properties.kind === "area" && OPEN.includes(f.properties.class))))
      .map((f) => {
        const r = f.geometry.coordinates[0];
        return [r, Math.min(...r.map((c) => c[0])), Math.min(...r.map((c) => c[1])),
                Math.max(...r.map((c) => c[0])), Math.max(...r.map((c) => c[1]))];
      });
    const blocked = (x, y) => blockers.some(([r, x0, y0, x1, y1]) =>
      x >= x0 && x <= x1 && y >= y0 && y <= y1 && insideRing(x, y, r));
    const shown = (x, y) => (!edge || insideRing(x, y, edge.geometry.coordinates[0])) && !blocked(x, y);
    const dLat = 10 / 110574, dLon = 10 / (111320 * Math.cos((10.73 * Math.PI) / 180));
    const rnd = (a, b) => { const v = Math.sin(a * 12.9898 + b * 78.233) * 43758.5453; return v - Math.floor(v); };
    for (const f of geo.features) {
      const p = f.properties;
      if (p.kind !== "area" || p.class !== "trees") continue;
      const polys = f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates;
      for (const poly of polys) {
        let x0 = 180, y0 = 90, x1 = -180, y1 = -90;
        for (const [x, y] of poly[0]) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
        for (let i = Math.floor(y0 / dLat); i * dLat <= y1; i++) {
          for (let j = Math.floor(x0 / dLon); j * dLon <= x1; j++) {
            const y = (i + 0.15 + rnd(i, j) * 0.7) * dLat, x = (j + 0.15 + rnd(j, i) * 0.7) * dLon;
            if (insideRing(x, y, poly[0]) && !poly.slice(1).some((h) => insideRing(x, y, h)) && shown(x, y)) {
              // Variant: mostly rain trees and neem, about one in fourteen a flowering gulmohar, a few palms.
              const r = rnd(i + 3, j + 11);
              const v = r < 0.07 ? 3 : r < 0.12 ? 4 : r < 0.4 ? 1 : r < 0.55 ? 2 : r < 0.75 ? 0 : (i + j) % 2 ? 0 : 1;
              out.push({ type: "Feature", properties: { s: (v === 2 ? 0.6 : 0.8) + rnd(i + 7, j) * 0.5, v },
                         geometry: { type: "Point", coordinates: [x, y] } });
            }
          }
        }
      }
    }
    return { type: "FeatureCollection", features: out };
  }

  // One label point per named place (area centroid of its largest ring). Labelling
  // the polygons directly repeats big ones (football ground) across tile edges.
  function labelPoints(geo) {
    const ringCentroid = (r) => {
      let a = 0, x = 0, y = 0;
      for (let i = 0; i < r.length - 1; i++) {
        const k = r[i][0] * r[i + 1][1] - r[i + 1][0] * r[i][1];
        a += k; x += (r[i][0] + r[i + 1][0]) * k; y += (r[i][1] + r[i + 1][1]) * k;
      }
      return a ? [[x / (3 * a), y / (3 * a)], Math.abs(a)] : [r[0], 0];
    };
    const out = [];
    for (const f of geo.features) {
      const p = f.properties, g = f.geometry;
      if (!p.name || p.kind === "campus" || p.kind === "road" || !(p.zone || p.kind === "poi")) continue;
      let at;
      if (Array.isArray(p.label_at) && p.label_at.length === 2) at = p.label_at; // set in the map data
      else if (g.type === "Point") at = g.coordinates;
      else {
        const rings = g.type === "Polygon" ? [g.coordinates[0]] : g.coordinates.map((q) => q[0]);
        const [c] = rings.map(ringCentroid).sort((u, v) => v[1] - u[1])[0];
        // concave shapes: fall back to the vertex average if the centroid lands outside
        at = rings.some((r) => insideRing(c[0], c[1], r)) ? c : centroid(g);
      }
      out.push({ type: "Feature", properties: p, geometry: { type: "Point", coordinates: at } });
    }
    return { type: "FeatureCollection", features: out };
  }

  // Everything outside the map boundary is painted over with the background:
  // a world-sized polygon with the boundary as its hole.
  function outsideMask(geo) {
    const edge = geo.features.find((f) => f.properties.kind === "boundary");
    if (!edge) return EMPTY;
    const world = [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]];
    return { type: "Feature", properties: {},
             geometry: { type: "Polygon", coordinates: [world, edge.geometry.coordinates[0]] } };
  }

  // ---- Paint, per layer, derived from the theme ----------------------------
  // Kept in one place so style() (initial) and setTheme() (live) cannot drift.
  function paints(t) {
    const a = t.a;
    // Open auditorium (plain buildings): stone seating tiers, a brick stage, pale columns.
    const plainColor = ["match", ["get", "class"], "stage", a.stage, "column", a.column, a.stone];
    // Roof pattern from the building's `roof` material (survey); RCC when unknown.
    const roofPattern = ["concat", "p-roof-", ["downcase", ["coalesce", ["get", "roof"], "CONC"]]];
    // Roof extras (skylights, light wells, domes, tower): colour key + tier shading.
    const extraColor = ["match", ["get", "ck"],
      ...Object.entries(a.extra).flatMap(([k, c]) => [0, 1, 2, 3, 4].flatMap((i) => [`${k}-${i}`, mix(c, "#ffffff", i * 0.07)])),
      a.extra.white];
    const roadColor = (cls, major, path, track, other) => ["match", ["get", "class"], "major", major, "track", track, "path", path, other];
    return {
      bg: { "background-color": t.land },
      campus: { "fill-pattern": "p-lawn" },
      // The college boundary wall: solid, about 0.6 m thick, never thinner than 1.6 px.
      "campus-edge": { "line-color": t.wall, "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, px(0.6, 15, 1.6), 22, px(0.6, 22, 1.6)] },
      "road-centre": { "line-color": "#ffffff", "line-opacity": t.dark ? 0.55 : 0.85, "line-dasharray": [3, 3],
                       "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, 0.5, 22, px(0.15, 22, 0.5)] },
      // The main gate: a bold bar across the entrance (no pin: a primary
      // dot there read as someone's location).
      "gate-bar": { "line-color": t.primary, "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, px(2, 15, 3), 22, px(2, 22, 3)] },
      "area-other": { "fill-color": t.areaOther, "fill-outline-color": t.border },
      // Zoomed out, canopy areas are a crown texture with a soft shadow; closer
      // in it fades away and the individual trees (layer "trees") take over.
      "area-trees-shadow": { "fill-color": a.treeShadow, "fill-translate": [2, 3],
                             "fill-opacity": ["interpolate", ["linear"], ["zoom"], 15.8, a.treeShadowOp, 16.6, 0] },
      "area-trees": { "fill-pattern": "p-trees", "fill-opacity": ["interpolate", ["linear"], ["zoom"], 15.8, 1, 16.6, 0] },
      "area-water-edge": { "line-color": a.waterEdge, "line-width": zw(1, 2.5) },
      "area-paved": { "fill-color": t.paved, "fill-outline-color": a.pavedEdge },
      "area-laterite": { "fill-pattern": "p-laterite" },
      "area-garden": { "fill-pattern": "p-garden" },
      "area-track": { "fill-pattern": "p-track" },
      "area-court": { "fill-color": ["match", ["get", "sport"], "tennis", a.court, a.courtAlt] },
      "area-pitch-edge": { "line-color": a.pitchLine, "line-width": zw(0.5, 2) },
      "area-sports-edge": { "line-color": mix(t.border, t.primary, 0.3), "line-width": 1 },
      "walkway-glow": { "line-color": t.primary, "line-opacity": t.dark ? 0.2 : 0.12, "line-width": metresBy(5, 3), "line-blur": 2 },
      "road-case": { "line-color": roadColor("", t.roadMajorCase, t.roadCase, a.lateriteRut, a.asphEdge), "line-width": metresBy(1.2, 1.4) },
      road: { "line-color": roadColor("", t.roadMajor, t.roadPath, a.laterite, t.roadFill), "line-width": metresBy(0, 0.8) },
      // The foot-over-bridge over NH83: a blue covered steel truss.
      "bridge-case": { "line-color": a.bridgeEdge, "line-width": metresBy(1.6, 2.5) },
      bridge: { "line-color": a.bridge, "line-width": metresBy(0, 1.5) },
      outside: { "fill-color": t.land },
      "outside-edge": { "line-color": t.border, "line-width": 1.5 },
      trees: { "icon-opacity": ["interpolate", ["linear"], ["zoom"], 15.8, 0, 16.4, 1] },
      // Buildings: cream walls with windows (pattern), capped by a terracotta
      // roof slab. `height` (metres) overrides levels for low structures.
      buildings: { "fill-extrusion-pattern": "p-wall", "fill-extrusion-height": BUILDING_H,
                   "fill-extrusion-opacity": 1, "fill-extrusion-vertical-gradient": true },
      "building-roofs": { "fill-extrusion-pattern": roofPattern, "fill-extrusion-base": BUILDING_H,
                          "fill-extrusion-height": ["+", BUILDING_H, ROOF_M],
                          "fill-extrusion-opacity": 1, "fill-extrusion-vertical-gradient": false },
      "buildings-long": { "fill-extrusion-color": a.wall, "fill-extrusion-height": BUILDING_H,
                          "fill-extrusion-opacity": 1, "fill-extrusion-vertical-gradient": true },
      "buildings-plain": { "fill-extrusion-color": plainColor, "fill-extrusion-height": BUILDING_H,
                           "fill-extrusion-opacity": 0.97, "fill-extrusion-vertical-gradient": true },
      "roof-extras": { "fill-extrusion-color": extraColor, "fill-extrusion-base": ["get", "base"],
                       "fill-extrusion-height": ["get", "top"], "fill-extrusion-opacity": 1,
                       "fill-extrusion-vertical-gradient": true },
      // Canopies (kind "roof") floating over what they shelter: a faint membrane, solid ribs.
      roofs: { "fill-extrusion-color": t.dark ? mix(t.surface, t.text, 0.6) : "#ffffff",
               "fill-extrusion-base": ["coalesce", ["get", "base"], 6], "fill-extrusion-height": ["coalesce", ["get", "height"], 6.5],
               "fill-extrusion-opacity": t.dark ? 0.14 : 0.3, "fill-extrusion-vertical-gradient": false },
      "roof-ribs": { "fill-extrusion-color": t.dark ? mix(t.surface, t.text, 0.5) : mix(t.border, t.text, 0.25),
                     "fill-extrusion-base": ["coalesce", ["get", "base"], 6], "fill-extrusion-height": ["coalesce", ["get", "height"], 6.5],
                     "fill-extrusion-opacity": 0.95 },
      // Ground shadows, sun in the north-west: a near, darker one and a far,
      // fainter one so the edge looks soft. Offsets are metres on the ground.
      "building-shadow-far": { "fill-color": t.dark ? "#000000" : "#1c2414",
                               "fill-opacity": t.dark ? 0.25 : 0.14, "fill-translate": shadowBy(3, 4), "fill-antialias": false },
      "building-shadow": { "fill-color": t.dark ? "#000000" : "#1c2414",
                           "fill-opacity": t.dark ? 0.32 : 0.24, "fill-translate": shadowBy(1.2, 1.6), "fill-antialias": false },
      "building-outline": { "line-color": a.edge, "line-width": 0.8, "line-opacity": t.dark ? 0.8 : 0.6 },
      "highlight-fill": { "fill-color": t.primary, "fill-opacity": 0.28 },
      highlight: { "fill-extrusion-color": mix(t.surface_alt, t.primary, 0.7),
                   "fill-extrusion-height": ["+", BUILDING_H, ROOF_M + 0.4],
                   "fill-extrusion-opacity": 0.92, "fill-extrusion-vertical-gradient": true },
      "highlight-line": { "line-color": t.primary, "line-width": 2.5, "line-opacity": 0.95 },
      "me-acc": { "circle-color": t.primary, "circle-opacity": t.dark ? 0.22 : 0.18,
                  "circle-radius": ["interpolate", ["exponential", 2], ["zoom"], 0, 0, 22, ["get", "acc_px"]],
                  "circle-pitch-alignment": "map" },
      me: { "circle-color": t.primary, "circle-radius": 7.5, "circle-stroke-color": t.dark ? t.on_primary : t.surface,
            "circle-stroke-width": 2.5 },
      "road-labels": { "text-color": t.text_muted, "text-halo-color": t.halo, "text-halo-width": 1.2 },
      "labels-major": { "text-color": ["match", ["get", "kind"], "building", t.text, t.text_secondary],
                        "text-halo-color": t.halo, "text-halo-width": 1.6 },
      labels: { "text-color": ["match", ["get", "kind"], "building", t.text, t.text_secondary],
                "text-halo-color": t.halo, "text-halo-width": 1.6 },
    };
  }

  // Sun in the north-west; cooler and dimmer at night.
  const sun = (t) => ({ anchor: "map", position: [1.15, 315, 40], intensity: t.dark ? 0.3 : 0.45,
                        color: t.dark ? "#c8d4ff" : "#fff6e6" });

  function style(geo, t) {
    t = t || readTheme();
    markLongWalls(geo);
    const P = paints(t);
    const area = (cls) => ["all", ["==", ["get", "kind"], "area"], ["==", ["get", "class"], cls]];
    const court = ["all", area("pitch"), ["in", ["get", "sport"], ["literal", COURT]]];
    const isBuilding = ["==", ["get", "kind"], "building"];
    const labelLayout = {
      "text-field": ["get", "name"],
      "text-font": [FONT],
      "text-size": ["interpolate", ["linear"], ["zoom"], 15, 10, 18, 12.5, 20, 15],
      "text-max-width": 7,
      "text-padding": 6,
      "text-variable-anchor": ["center", "top", "bottom", "left", "right"],
      "text-radial-offset": 0,
      // Lower wins: places marked important in the map data, then food buildings,
      // other buildings, food pins, areas, other pins.
      "symbol-sort-key": ["case", ["to-boolean", ["get", "important"]], -1,
        ["==", ["get", "kind"], "building"], ["match", ["get", "class"], "food", 0, 1],
        ["==", ["get", "kind"], "poi"], ["match", ["get", "class"], "food", 2, 4],
        3],
    };
    return {
      version: 8,
      // Sun in the north-west, fixed to the map like the ground shadows, so
      // the lit walls and the shadows agree as the map turns.
      light: sun(t),
      glyphs: "onm://fonts/{fontstack}/{range}.pbf",
      sources: {
        campus: { type: "geojson", data: geo, attribution: geo.attribution },
        me: { type: "geojson", data: EMPTY },
        trees: { type: "geojson", data: treePoints(geo) },
        labels: { type: "geojson", data: labelPoints(geo) },
        roofx: { type: "geojson", data: roofExtras(geo) },
        outside: { type: "geojson", data: outsideMask(geo) },
      },
      layers: [
        { id: "bg", type: "background", paint: P.bg },
        { id: "campus", type: "fill", source: "campus", filter: ["==", ["get", "kind"], "campus"], paint: P.campus },
        // Areas: textured by class; courts get a flat clay colour and a light edge.
        { id: "area-other", type: "fill", source: "campus",
          filter: ["all", ["==", ["get", "kind"], "area"], ["!", ["in", ["get", "class"],
            ["literal", ["park", "trees", "pitch", "water", "farm", "parking", "bare", "construction", "paved", "laterite", "garden", "track"]]]]],
          paint: P["area-other"] },
        // Canopy casts a soft shadow down-right, so tree cover reads as raised.
        { id: "area-trees-shadow", type: "fill", source: "campus", filter: area("trees"), paint: P["area-trees-shadow"] },
        { id: "area-trees", type: "fill", source: "campus", filter: area("trees"), paint: P["area-trees"] },
        ...[["park", "p-grass"], ["farm", "p-farm"], ["parking", "p-parking"],
            ["bare", "p-bare"], ["water", "p-water"], ["construction", "p-construction"]].map(([cls, img]) => (
          { id: `area-${cls}`, type: "fill", source: "campus", filter: area(cls), paint: { "fill-pattern": img } })),
        { id: "area-water-edge", type: "line", source: "campus", filter: area("water"), paint: P["area-water-edge"] },
        { id: "area-paved", type: "fill", source: "campus", filter: area("paved"), paint: P["area-paved"] },
        // Red earth: class "laterite", or any area whose `surface` is laterite (cricket ground, forecourt).
        { id: "area-laterite", type: "fill", source: "campus",
          filter: ["all", ["==", ["get", "kind"], "area"], ["any", ["==", ["get", "class"], "laterite"], ["==", ["get", "surface"], "laterite"]]],
          paint: P["area-laterite"] },
        { id: "area-garden", type: "fill", source: "campus", filter: area("garden"), paint: P["area-garden"] },
        { id: "area-track", type: "fill", source: "campus", filter: area("track"), paint: P["area-track"] },
        { id: "area-pitch", type: "fill", source: "campus", filter: ["all", area("pitch"), ["!", court], ["!=", ["get", "surface"], "laterite"]],
          paint: { "fill-pattern": "p-pitch" } },
        { id: "area-court", type: "fill", source: "campus", filter: court, paint: P["area-court"] },
        { id: "area-pitch-edge", type: "line", source: "campus", filter: area("pitch"), paint: P["area-pitch-edge"] },
        { id: "area-sports-edge", type: "line", source: "campus", filter: area("sports"), paint: P["area-sports-edge"] },
        { id: "highlight-fill", type: "fill", source: "campus", filter: ["==", ["get", "id"], ""], paint: P["highlight-fill"] },
        // Roads and paths at their real width (ROAD_M): a casing under a clean fill.
        { id: "walkway-glow", type: "line", source: "campus", filter: ["==", ["get", "walkway"], true],
          layout: { "line-cap": "round", "line-join": "round" }, paint: P["walkway-glow"] },
        { id: "road-case", type: "line", source: "campus", filter: roadIs("major", "minor", "track", "path"),
          layout: { "line-cap": "round", "line-join": "round", "line-sort-key": ROAD_SORT }, paint: P["road-case"] },
        { id: "road", type: "line", source: "campus", filter: roadIs("major", "minor", "track", "path"),
          layout: { "line-cap": "round", "line-join": "round", "line-sort-key": ROAD_SORT }, paint: P.road },
        { id: "road-centre", type: "line", source: "campus", minzoom: 16, filter: roadIs("major"),
          layout: { "line-cap": "butt", "line-join": "round" }, paint: P["road-centre"] },
        { id: "bridge-case", type: "line", source: "campus", filter: roadIs("bridge"),
          layout: { "line-cap": "round" }, paint: P["bridge-case"] },
        { id: "bridge", type: "line", source: "campus", filter: roadIs("bridge"),
          layout: { "line-cap": "round" }, paint: P.bridge },
        // The boundary wall sits over areas and roads.
        { id: "campus-edge", type: "line", source: "campus", filter: ["==", ["get", "kind"], "campus"],
          layout: { "line-join": "round" }, paint: P["campus-edge"] },
        // Blank out everything beyond the map boundary (areas and roads that cross it).
        { id: "outside", type: "fill", source: "outside", paint: P.outside },
        { id: "outside-edge", type: "line", source: "outside", paint: P["outside-edge"] },
        // Individual trees inside canopy areas, from zoom 15.8 (~7 m crown,
        // shape, colour and size varied per tree; image "tree-<v>").
        { id: "trees", type: "symbol", source: "trees", minzoom: 15.8,
          layout: {
            "icon-image": ["concat", "tree-", ["to-string", ["get", "v"]]],
            "icon-allow-overlap": true, "icon-ignore-placement": true,
            "icon-rotation-alignment": "map", "icon-pitch-alignment": "map",
            "icon-size": ["interpolate", ["exponential", 2], ["zoom"],
              15.8, ["*", ["get", "s"], 0.21], 20, ["*", ["get", "s"], 3.9]],
          },
          paint: P.trees },
        { id: "building-shadow-far", type: "fill", source: "campus", filter: isBuilding,
          paint: P["building-shadow-far"] },
        { id: "building-shadow", type: "fill", source: "campus", filter: isBuilding,
          paint: P["building-shadow"] },
        { id: "building-outline", type: "line", source: "campus", filter: isBuilding, paint: P["building-outline"] },
        { id: "buildings", type: "fill-extrusion", source: "campus",
          filter: ["all", isBuilding, WALLED, ["!", ["to-boolean", ["get", "long_wall"]]]], paint: P.buildings },
        { id: "buildings-long", type: "fill-extrusion", source: "campus",
          filter: ["all", isBuilding, WALLED, ["to-boolean", ["get", "long_wall"]]], paint: P["buildings-long"] },
        { id: "building-roofs", type: "fill-extrusion", source: "campus",
          filter: ["all", isBuilding, WALLED], paint: P["building-roofs"] },
        { id: "buildings-plain", type: "fill-extrusion", source: "campus",
          filter: ["all", isBuilding, ["in", ["get", "class"], ["literal", PLAIN]]], paint: P["buildings-plain"] },
        { id: "roof-extras", type: "fill-extrusion", source: "roofx", minzoom: 15.5, paint: P["roof-extras"] },
        { id: "roof-ribs", type: "fill-extrusion", source: "campus", minzoom: 16.5,
          filter: ["all", ["==", ["get", "kind"], "roof"], ["==", ["get", "class"], "rib"]], paint: P["roof-ribs"] },
        { id: "roofs", type: "fill-extrusion", source: "campus", minzoom: 16.5,
          filter: ["all", ["==", ["get", "kind"], "roof"], ["!=", ["get", "class"], "rib"]], paint: P.roofs },
        { id: "highlight", type: "fill-extrusion", source: "campus",
          filter: ["all", isBuilding, ["==", ["get", "id"], ""]], paint: P.highlight },
        { id: "highlight-line", type: "line", source: "campus", filter: ["all", ["!=", ["get", "kind"], "building"], ["==", ["get", "id"], ""]],
          layout: { "line-join": "round" }, paint: P["highlight-line"] },
        { id: "me-acc", type: "circle", source: "me", paint: P["me-acc"] },
        { id: "me", type: "circle", source: "me", paint: P.me },
        { id: "gate-bar", type: "line", source: "campus", filter: roadIs("gatebar"), layout: { "line-cap": "round" }, paint: P["gate-bar"] },
        { id: "road-labels", type: "symbol", source: "campus", minzoom: 16.5,
          filter: ["all", ["==", ["get", "kind"], "road"], ["!=", ["get", "name"], ""]],
          layout: { "symbol-placement": "line", "text-field": ["get", "name"], "text-font": [FONT], "text-size": 11 },
          paint: P["road-labels"] },
        // GPU-rendered labels with collision detection. Zoomed out only the
        // landmarks show (important places, food, lecture halls); everything
        // else appears from zoom 17.
        { id: "labels-major", type: "symbol", source: "labels", minzoom: 15, maxzoom: 17, layout: labelLayout,
          filter: ["any", ["to-boolean", ["get", "important"]], ["in", ["get", "class"], ["literal", ["food", "academic", "worship"]]]],
          paint: P["labels-major"] },
        { id: "labels", type: "symbol", source: "labels", minzoom: 17, layout: labelLayout, paint: P.labels },
      ],
    };
  }

  const buildingLayers = ["buildings", "buildings-long", "building-roofs", "buildings-plain", "roof-extras", "roofs", "roof-ribs", "highlight"];
  // Keep MapLibre footprints queryable even at zooms where three.js draws them.
  function buildingOpacity(id, opacity) {
    return buildings3d && buildingLayers.includes(id) ? ["step", ["zoom"], opacity, buildings3d.minzoom, 0] : opacity;
  }

  async function installBuildings(owner, geo) {
    if (!geo.features.some(f => f.properties.kind === "building")) return;
    const deadline = Date.now() + 1000;
    while (!window.THREE || !window.opennetBuildings3d) {
      if (map !== owner || Date.now() > deadline) return;
      await new Promise(resolve => setTimeout(resolve, 30));
    }
    if (map !== owner) return;
    const updateOpacity = () => {
      const styles = paints(theme);
      for (const id of buildingLayers) {
        if (owner.getLayer(id)) owner.setPaintProperty(id, "fill-extrusion-opacity",
          buildingOpacity(id, styles[id]["fill-extrusion-opacity"]));
      }
    };
    const fallback = () => {
      if (map !== owner || !buildings3d) return;
      const { id } = buildings3d;
      buildings3d = null;
      if (owner.getLayer(id)) owner.removeLayer(id);
      updateOpacity();
    };
    try {
      buildings3d = window.opennetBuildings3d(geo, owner.getCenter(), theme, fallback, { buildingTop, plainClasses: PLAIN, patterns, patternCanvas });
      if (!buildings3d) return;
      owner.addLayer(buildings3d, "roof-extras");
      buildings3d.highlight(selectedId);
      // MapLibre snapshots its style in its canvas loss handler. Restore the
      // extrusion paints before that snapshot so they survive context recovery.
      const canvas = owner.getCanvas();
      canvas.addEventListener("webglcontextlost", fallback, { capture: true, once: true });
      cleanup.push(() => canvas.removeEventListener("webglcontextlost", fallback, true));
      updateOpacity();
    } catch {
      fallback();
    }
  }

  // Re-read the --c-* vars and repaint in place (no data reload).
  function setTheme() {
    if (!map || !map.isStyleLoaded()) { if (map) map.once("idle", setTheme); return; }
    const t = readTheme();
    const sameAsBefore = theme && JSON.stringify({ ...theme, a: 0 }) === JSON.stringify({ ...t, a: 0 });
    theme = t;
    if (sameAsBefore) return;
    buildings3d?.setTheme(t);
    map.setLight(sun(t));
    for (const [id, props] of Object.entries(paints(t))) {
      if (!map.getLayer(id)) continue;
      for (const [k, v] of Object.entries(props)) {
        map.setPaintProperty(id, k, k === "fill-extrusion-opacity" ? buildingOpacity(id, v) : v);
      }
    }
    for (const [id, p] of Object.entries(patterns(t))) {
      if (map.hasImage(id)) map.updateImage(id, drawPattern(p));
    }
    for (let i = 0; i < TREE_VARIANTS; i++) {
      if (map.hasImage(`tree-${i}`)) map.updateImage(`tree-${i}`, treeImage(t, i));
    }
    renderFriends();
  }

  function startGps() {
    if (!navigator.geolocation) {
      send({ kind: "error", message: "Location is not available in this WebView" });
      return;
    }
    watchId = navigator.geolocation.watchPosition(
      (p) => {
        setMe(p.coords.latitude, p.coords.longitude, p.coords.accuracy);
        send({ kind: "fix", lat: p.coords.latitude, lon: p.coords.longitude,
               accuracy: p.coords.accuracy, simulated: false });
      },
      (e) => send({ kind: "error", message: `GPS error ${e.code}: ${e.message}` }),
      { enableHighAccuracy: true, maximumAge: 5000, timeout: 30000 },
    );
  }

  function ringBox(geom) {
    const polys = geom.type === "Polygon" ? [geom.coordinates] : geom.type === "MultiPolygon" ? geom.coordinates : null;
    if (!polys) return [geom.coordinates, geom.coordinates];
    let x0 = 180, y0 = 90, x1 = -180, y1 = -90;
    for (const p of polys) for (const [x, y] of p[0]) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
    return [[x0, y0], [x1, y1]];
  }

  // The select message for a zone: what the card shows (class, floors, height, about from the map data).
  function selectMsg(id, name) {
    const p = zoneProps[id] || {};
    return { kind: "select", id, name: name || (zoneInfo[id] && zoneInfo[id].name) || null,
             class: p.class ?? null, levels: p.levels ?? null, height: p.height ?? null, about: p.about ?? null };
  }

  // Tapping a zone selects it; empty map clears. Placement (simulated source) owns taps.
  function selectAt(point) {
    if (source === "sim") return;
    endTour();
    const layers = ["buildings", "buildings-long", "building-roofs", "buildings-plain", "area-laterite", "area-garden", "area-track", "area-other", "area-pitch", "area-court", "area-park", "area-farm", "area-parking",
      "area-construction", "area-bare", "area-paved"].filter((l) => map.getLayer(l));
    const hit = map.queryRenderedFeatures(point, { layers })
      .find((f) => f.properties && f.properties.id && f.properties.zone && f.properties.kind !== "campus");
    if (hit) {
      highlight(hit.properties.id);
      send(selectMsg(hit.properties.id, hit.properties.name));
    } else {
      highlight(null);
      send({ kind: "select", id: null, name: null, class: null, levels: null, height: null, about: null });
    }
  }

  // opts: {glyphs: base64 PBF, simulateTaps: bool}
  async function start(dioxus, geo, opts) {
    send = (m) => dioxus.send(m);
    // Wait for our container and for the separately-evaluated MapLibre bundle.
    const deadline = Date.now() + 15000;
    while (!(document.getElementById("campus-map") && window.maplibregl)) {
      if (Date.now() > deadline) {
        send({ kind: "error", message: "MapLibre failed to load" });
        return;
      }
      await new Promise((r) => setTimeout(r, 30));
    }
    registerGlyphs(opts.glyphs);
    injectCss();
    centroids = {};
    zoneInfo = {};
    zoneProps = {};
    const anchors = {};
    for (const f of labelPoints(geo).features) anchors[f.properties.id] = f.geometry.coordinates;
    for (const f of geo.features) {
      if (f.properties.zone && f.properties.kind !== "campus") {
        centroids[f.properties.id] = anchors[f.properties.id] || centroid(f.geometry);
        zoneInfo[f.properties.id] = { name: f.properties.name, bbox: ringBox(f.geometry) };
        const p = f.properties;
        zoneProps[p.id] = { class: p.class, levels: p.levels, height: p.height, about: p.about };
      }
    }
    tour = null;
    tourList = buildTour(geo);
    campusBounds = bounds(geo);
    const b = campusBounds;
    const container = document.getElementById("campus-map");
    theme = readTheme();
    map = new maplibregl.Map({
      container,
      style: style(geo, theme),
      bounds: b,
      fitBoundsOptions: { padding: 12 },
      // The view never leaves the map boundary: no slack past the edge, and
      // MapLibre also stops zooming out once the boundary fills the screen.
      maxBounds: b,
      minZoom: 14.5,
      maxZoom: 20.5,
      pitch: 35,
      maxPitch: 60,
      // Phones report DPR 3+; rendering at 2x looks the same and is far cheaper.
      pixelRatio: Math.min(window.devicePixelRatio || 1, 2),
      attributionControl: false,
      fadeDuration: reduced() ? 0 : 200,
    });
    map.on("styleimagemissing", (e) => (String(e.id).startsWith("tree-") ? addTreeIcon(map, e.id) : addPattern(map, e.id)));
    // Compact OSM attribution (licence requirement), bottom-left; nothing else on the map.
    map.addControl(new maplibregl.AttributionControl({ compact: true }), "bottom-left");
    map.on("error", (e) => send({ kind: "error", message: String(e.error && e.error.message) }));
    // The compact attribution starts open on wide cards; keep it collapsed to its (i) button.
    const collapseAttrib = () => {
      const el = container.querySelector(".maplibregl-ctrl-attrib");
      if (el) { el.classList.remove("maplibregl-compact-show"); el.removeAttribute("open"); }
    };
    map.on("load", () => {
      map.jumpTo(homeCamera());
      if (opts.buildings3d !== false) void installBuildings(map, geo);
      collapseAttrib();
      map.once("idle", collapseAttrib);
      send({ kind: "ready" });
      if (tourList.length) send({ kind: "tour", state: "available", total: tourList.length });
      if (source === "gps") startGps();
    });
    map.on("click", (e) => selectAt(e.point));
    // The container can be laid out after the map is created; keep the canvas in sync.
    const ro = new ResizeObserver(() => map && map.resize());
    ro.observe(container);
    cleanup.push(() => ro.disconnect());
    watchTheme();
    installPlacement(opts.simulateTaps);
    // Keep the eval channel open for as long as the map lives.
    await new Promise(() => {});
  }

  // Re-theme when the app flips light/dark: data-theme (or class/style) changes
  // on the themed element, or the OS colour scheme changes.
  function watchTheme() {
    let queued = false;
    const later = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => { queued = false; setTheme(); });
    };
    const mo = new MutationObserver(later);
    const opts = { attributes: true, attributeFilter: ["data-theme", "class", "style"] };
    const el = themeElement();
    mo.observe(el, opts);
    if (el !== document.documentElement) mo.observe(document.documentElement, opts);
    cleanup.push(() => mo.disconnect());
    if (window.matchMedia) {
      const mq = window.matchMedia("(prefers-color-scheme: dark)");
      mq.addEventListener("change", later);
      cleanup.push(() => mq.removeEventListener("change", later));
    }
  }

  // --- Location simulator (see docs/campus-map.md, "Testing without being on campus") ---

  // "sim" stops the real GPS watch so only simulated fixes reach Rust; "gps" restarts it.
  function setSource(s) {
    source = s === "sim" ? "sim" : "gps";
    if (source === "sim" && watchId !== null) {
      navigator.geolocation.clearWatch(watchId);
      watchId = null;
    } else if (source === "gps" && watchId === null && map && map.loaded()) {
      startGps();
    }
  }

  // A simulated fix: draw it, move the camera ("fly" | "follow" | "none"), report it to Rust.
  function simFix(lat, lon, acc, move) {
    setMe(lat, lon, acc);
    if (map && move === "fly") {
      map.flyTo({ center: [lon, lat], zoom: Math.max(map.getZoom(), 18), duration: dur(900) });
    } else if (map && move === "follow" && !map.getBounds().contains([lon, lat])) {
      map.easeTo({ center: [lon, lat], duration: dur(600) });
    }
    send({ kind: "fix", lat, lon, accuracy: acc, simulated: true });
  }

  // In simulated mode you place yourself on the map: click on desktop, long-press
  // (~500 ms without dragging) on touch screens, so a normal tap still pans.
  function installPlacement(clickToPlace) {
    const place = (ll) => {
      if (source !== "sim") return;
      if (navigator.vibrate) navigator.vibrate(15);
      simFix(ll.lat, ll.lng, 5, "none");
    };
    if (clickToPlace) map.on("click", (e) => place(e.lngLat));
    let timer = null;
    let origin = null;
    const cancel = () => { clearTimeout(timer); timer = null; };
    map.on("touchstart", (e) => {
      cancel();
      if (source !== "sim" || e.points.length !== 1) return;
      origin = e.point;
      const ll = e.lngLat;
      timer = setTimeout(() => { timer = null; place(ll); }, 500);
    });
    map.on("touchmove", (e) => {
      if (timer && (e.points.length !== 1 || Math.hypot(e.point.x - origin.x, e.point.y - origin.y) > 10)) cancel();
    });
    map.on("touchend", cancel);
    map.on("touchcancel", cancel);
  }

  function highlight(id) {
    selectedId = id;
    buildings3d?.highlight(id);
    if (!map) return;
    const match = ["==", ["get", "id"], id || ""];
    if (map.getLayer("highlight")) map.setFilter("highlight", ["all", ["==", ["get", "kind"], "building"], match]);
    if (map.getLayer("highlight-fill")) map.setFilter("highlight-fill", match);
    // Buildings are highlighted by the extrusion itself; the outline is for flat areas.
    if (map.getLayer("highlight-line")) map.setFilter("highlight-line", ["all", ["!=", ["get", "kind"], "building"], match]);
  }

  // Fit the camera to one zone and highlight it.
  function flyToZone(id) {
    const z = zoneInfo[id];
    if (!map || !z) return;
    highlight(id);
    const [[x0, y0], [x1, y1]] = z.bbox;
    const cam = map.cameraForBounds([[x0, y0], [x1, y1]], { padding: 48, maxZoom: 19.5 });
    if (cam) map.easeTo({ ...cam, duration: dur(800) });
    else map.easeTo({ center: centroids[id], zoom: 18.5, duration: dur(800) });
  }

  // A friend's shared spot (a 10 m grid spot): ease the camera there.
  function flyToPoint(lat, lon) {
    if (!map || !Number.isFinite(lat) || !Number.isFinite(lon)) return;
    highlight("");
    map.easeTo({ center: [lon, lat], zoom: Math.max(map.getZoom(), 18.5), duration: dur(800) });
  }

  // Campus camera: the boundary centred in the card, 16 px padding, tilt included.
  // It is measured by projecting the boundary corners (the tilt and perspective make a
  // plain cameraForBounds leave empty bands). On a card narrower than the campus is
  // wide it fits the height and crops the sides (at most 1.3 zoom levels past "contain").
  function homeCamera() {
    const pad = 16, pitch = 35;
    const el = map.getContainer();
    const cw = el.clientWidth, ch = el.clientHeight;
    const [[x0, y0], [x1, y1]] = campusBounds;
    const corners = [[x0, y0], [x0, y1], [x1, y0], [x1, y1]];
    const saved = { center: map.getCenter(), zoom: map.getZoom(), pitch: map.getPitch(), bearing: map.getBearing() };
    map.jumpTo({ center: [(x0 + x1) / 2, (y0 + y1) / 2], bearing: 0, pitch, zoom: Math.max(map.getZoom(), 15) });
    const box = () => {
      const pts = corners.map((c) => map.project(c));
      const xs = pts.map((q) => q.x), ys = pts.map((q) => q.y);
      return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
    };
    let contain = null;
    for (let i = 0; i < 4; i++) {
      const b = box();
      const sContain = Math.min((cw - 2 * pad) / b.w, (ch - 2 * pad) / b.h);
      const sCover = (ch - 2 * pad) / b.h;
      const s = Math.min(sCover, sContain * 2 ** 1.3);
      if (contain === null) contain = sContain;
      map.setZoom(map.getZoom() + Math.log2(s));
      const a = box();
      const dx = cw / 2 - (a.x + a.w / 2), dy = ch / 2 - (a.y + a.h / 2);
      map.setCenter(map.unproject([cw / 2 - dx, ch / 2 - dy]));
    }
    const cam = { center: map.getCenter(), zoom: map.getZoom(), pitch, bearing: 0 };
    map.jumpTo(saved);
    return cam;
  }

  function recenter() {
    if (map && me) map.easeTo({ center: me, zoom: Math.max(map.getZoom(), 17.5), duration: dur(600) });
  }

  function resetView() {
    if (map && campusBounds) map.easeTo({ ...homeCamera(), duration: dur(600) });
  }

  // friends: [{name, key, lat?, lon?, zone?, label?, ago?}]. A grid spot comes
  // with lat/lon (its centre) and a label ("near LTC"); an older zone share
  // with `zone`, drawn at the zone's label point. One bubble card per spot,
  // its tail and dot on it: initial, name and "Place · 2 min ago"; friends
  // on the same spot share one card (overlapping avatars, "Surya, Arjun +1").
  function setFriends(friends) {
    lastFriends = Array.isArray(friends) ? friends : [];
    renderFriends();
  }

  // A stable colour per name, so a friend keeps theirs between polls.
  const FRIEND_COLORS = ["#2F7DE1", "#E2683A", "#9B4DCA", "#1F9E8F", "#D94A7A", "#B7791F"];
  function friendColor(name) {
    let h = 0x811c9dc5;
    for (const ch of String(name || "")) h = Math.imul(h ^ ch.codePointAt(0), 0x01000193) >>> 0;
    return FRIEND_COLORS[h % FRIEND_COLORS.length];
  }
  function initialOf(name) {
    return ([...String(name || "?").trim()][0] || "?").toUpperCase();
  }
  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text; // names come from other people: text only
    return e;
  }

  function renderFriends() {
    for (const m of friendMarkers) m.remove();
    friendMarkers = [];
    if (!map) return;
    const at = (f) => (Number.isFinite(f.lat) && Number.isFinite(f.lon) ? [f.lon, f.lat] : centroids[f.zone]);
    const byKey = {};
    for (const f of lastFriends) {
      if (!at(f)) continue;
      const key = f.key || f.zone;
      (byKey[key] = byKey[key] || []).push(f);
    }
    Object.values(byKey).forEach((list, k) => {
      const zone = list[0].zone || null;
      const place = list[0].label || (zone && zoneInfo[zone] && zoneInfo[zone].name) || "";
      const root = el("div", "onm-bub");
      const inner = el("div", "onm-in");
      inner.style.animationDelay = `${k * 70}ms`;
      const card = el("div", "onm-card");
      const avs = el("div", "onm-avs");
      for (const f of list.slice(0, 3)) {
        const a = el("span", "onm-av", initialOf(f.name));
        a.style.background = friendColor(f.name);
        avs.append(a);
      }
      const txt = el("div", "onm-txt");
      const first = (n) => String(n || "?").trim().split(/\s+/)[0];
      const names = list.length === 1
        ? String(list[0].name || "?")
        : list.slice(0, 2).map((f) => first(f.name)).join(", ") + (list.length > 2 ? ` +${list.length - 2}` : "");
      // "2 min ago" -> "2 min": the bubble is small; the list says it in full.
      const ago = (list.map((f) => f.ago).find(Boolean) || "").replace(/ ago$/, "").replace(/^just now$/, "now");
      // The place may shorten; the time always shows.
      const sub = el("span", "onm-sub");
      sub.append(el("i", "", place));
      if (ago) sub.append(el("em", "", `${place ? "\u00a0·\u00a0" : ""}${ago}`));
      txt.append(el("b", "", names), sub);
      card.append(avs, txt);
      const dot = el("span", "onm-dot");
      dot.style.background = friendColor(list[0].name);
      inner.append(card, dot);
      root.append(inner);
      root.title = list.map((f) => (f.ago ? `${f.name} · ${f.ago}` : f.name)).join("\n");
      root.addEventListener("click", (ev) => {
        if (source === "sim") return;
        ev.stopPropagation();
        if (zone) {
          endTour();
          highlight(zone);
          send(selectMsg(zone, place));
        } else {
          map.easeTo({ center: at(list[0]), zoom: Math.max(map.getZoom(), 18.5), duration: dur(600) });
        }
      });
      friendMarkers.push(new maplibregl.Marker({ element: root, anchor: "bottom" }).setLngLat(at(list[0])).addTo(map));
    });
  }

  // ---- Guided tour -------------------------------------------------------------
  const TOUR_MAX = 10;
  const metresBetween = (a, b) => Math.hypot((a[0] - b[0]) * 111320 * Math.cos((a[1] * Math.PI) / 180), (a[1] - b[1]) * 110574);

  // Landmarks: named zone buildings that are important, have a dome or roof detail, or are academic.
  // At most TOUR_MAX (important first, then domes/details, then academic; one per name), walked
  // in nearest-neighbour order starting at the main gate (or the first landmark when there is none).
  function buildTour(geo) {
    const rank = (p) => (p.important ? 3 : p.dome || p.roof_detail ? 2 : p.class === "academic" ? 1 : 0);
    const seen = new Set();
    const picks = geo.features
      .filter((f) => { const p = f.properties; return p.kind === "building" && p.zone && p.id && p.name && centroids[p.id] && rank(p) > 0; })
      .sort((a, b) => rank(b.properties) - rank(a.properties) || String(a.properties.name).localeCompare(String(b.properties.name)))
      .filter((f) => { const k = String(f.properties.name).toLowerCase(); return seen.has(k) ? false : (seen.add(k), true); })
      .slice(0, TOUR_MAX)
      .map((f) => ({ id: f.properties.id, name: f.properties.name, at: centroids[f.properties.id] }));
    const gate = geo.features.find((f) => f.properties.main_gate && f.geometry.type === "Point");
    let here = gate ? gate.geometry.coordinates : null;
    const left = picks.slice();
    const order = [];
    while (left.length) {
      let best = 0;
      if (here) for (let i = 1; i < left.length; i++) if (metresBetween(here, left[i].at) < metresBetween(here, left[best].at)) best = i;
      const [next] = left.splice(best, 1);
      order.push(next);
      here = next.at;
    }
    return order;
  }

  function tourStops() {
    return tourList.map(({ id, name }) => ({ id, name }));
  }

  function tourGo(i) {
    if (!map || !tourList.length) return;
    tour = { i: Math.max(0, Math.min(tourList.length - 1, i)) };
    const stop = tourList[tour.i];
    highlight(stop.id);
    send(selectMsg(stop.id, stop.name));
    send({ kind: "tour", state: "step", index: tour.i, total: tourList.length });
    const z = zoneInfo[stop.id];
    // Leave room at the top for the card.
    const view = { pitch: 50, bearing: map.getBearing() };
    const cam = z && map.cameraForBounds(z.bbox, { ...view, padding: { top: 150, bottom: 50, left: 40, right: 40 }, maxZoom: 19 });
    map.flyTo({ ...view, center: cam ? cam.center : stop.at, zoom: cam ? cam.zoom : 18.5, duration: dur(2200) });
  }

  function tourStart() {
    if (source === "sim" || !tourList.length) return;
    tourGo(0);
  }
  function tourNext() { if (tour) tourGo(tour.i + 1); }
  function tourPrev() { if (tour) tourGo(tour.i - 1); }

  // The tour is over (done, stopped, or the user tapped something else): tell Rust.
  function endTour() {
    if (!tour) return;
    tour = null;
    // A flight started by the last Next must not carry on to the old stop.
    if (map) map.stop();
    send({ kind: "tour", state: "end" });
  }

  // Stop the tour and clear the card.
  function tourStop() {
    if (!tour) return;
    endTour();
    highlight(null);
    send({ kind: "select", id: null, name: null, class: null, levels: null, height: null, about: null });
  }

  function stop() {
    tour = null;
    tourList = [];
    if (watchId !== null) navigator.geolocation.clearWatch(watchId);
    watchId = null;
    for (const c of cleanup) c();
    cleanup = [];
    if (buildings3d && map?.getLayer(buildings3d.id)) map.removeLayer(buildings3d.id);
    buildings3d = null;
    selectedId = null;
    if (map) map.remove();
    map = null;
    friendMarkers = [];
    lastFriends = [];
    send = () => {};
  }

  // Rust-side callers (GPS zone changes, the places list, the card's close
  // button) must not repaint over a running tour: a non-empty highlight or a
  // fly-to from outside ends the tour first, an empty highlight ends it too.
  function highlightFromApp(id) {
    if (tour) endTour();
    highlight(id);
  }
  function flyToZoneFromApp(id) {
    if (tour) endTour();
    flyToZone(id);
  }
  return { start, highlight: highlightFromApp, flyToZone: flyToZoneFromApp, flyToPoint, setFriends, recenter, resetView, stop, setSource, simFix, setTheme,
           tourStops, tourStart, tourNext, tourPrev, tourStop };
})();
