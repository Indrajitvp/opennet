// Campus map glue: runs inside the app WebView, talks to Rust over the Dioxus
// eval channel. MapLibre is loaded beforehand from the bundled UMD build.
//
// JS -> Rust:  {kind: "ready"} | {kind: "fix", lat, lon, accuracy, simulated} | {kind: "error", message}
//              | {kind: "select", id, name}   (tap on a zone; id/name null for empty map; not while source is "sim")
// Rust -> JS:  window.opennetMap.highlight(zoneId) / .flyToZone(zoneId) / .setFriends([{name, zone, ago?}])
//               .recenter() / .resetView() / .stop() / .setTheme()
//               .setSource("gps" | "sim") / .simFix(lat, lon, accuracy, move)
// Colours come from the app's --c-* CSS variables (read from .ui-theme); the
// cartographic accents (trees, water, pitches) live here in a light and a dark set.
window.opennetMap = (() => {
  const EMPTY = { type: "FeatureCollection", features: [] };
  const FONT = "Noto Sans Medium";
  let map = null;
  let watchId = null;
  let send = () => {};
  let friendMarkers = [];
  let centroids = {};
  let zoneInfo = {}; // id -> {name, bbox}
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
  // Cartographic accents, muted and green-leaning to sit with the sage palette.
  const ACCENT = {
    light: {
      grass: "#d4e5bd", grassMark: "#bdd6a2", canopy: "#a6c98e", crown1: "#8fb878", crown2: "#a3c88b", crown3: "#b9d7a2",
      pitch: "#bcd9a6", pitchStripe: "#b0d09a", pitchLine: "rgba(255,255,255,0.75)", water: "#b4d3d6", waterMark: "#9cc4c9",
      farm: "#e2e0c2", farmMark: "#d3d0aa", bare: "#e3dfca", bareMark: "#d1cbb0", court: "#cfae98", courtAlt: "#c8a58e",
      constr: "#b8a78a", treeShadow: "#4f7a45", treeShadowOp: 0.3,
      tree: ["rgba(40,70,40,0.25)", "#6f9e5a", "#88b570", "#a6cb8d"],
    },
    dark: {
      grass: "#123a2c", grassMark: "#1a4a38", canopy: "#0f3626", crown1: "#174a34", crown2: "#1f5a40", crown3: "#2a6e4e",
      pitch: "#15432f", pitchStripe: "#1a4d37", pitchLine: "rgba(218,241,222,0.45)", water: "#0f3a44", waterMark: "#16505c",
      farm: "#1b3326", farmMark: "#25422f", bare: "#1b3029", bareMark: "#27403a", court: "#5e4a3e", courtAlt: "#6a5445",
      constr: "#5b6652", treeShadow: "#000000", treeShadowOp: 0.35,
      tree: ["rgba(0,0,0,0.4)", "#1f5a3f", "#2a7050", "#3f8d65"],
    },
  };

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
    const a = ACCENT[dark ? "dark" : "light"];
    const t = { ...v, dark, a };
    t.land = v.bg;
    t.campus = mix(v.bg, v.surface_alt, dark ? 0.55 : 0.4);
    t.areaOther = mix(v.bg, v.surface_alt, 0.8);
    t.paved = mix(v.surface, v.bg, 0.5);
    t.halo = alpha(v.surface, 0.9);
    t.roadFill = dark ? mix(v.surface, v.text, 0.12) : mix(v.surface, "#ffffff", 0.6);
    // The highway (class major) is black asphalt with white lane dashes.
    t.roadMajor = dark ? "#0d1514" : "#33393a";
    t.roadMajorCase = dark ? mix(v.surface, v.text, 0.25) : "#1f2324";
    t.wall = dark ? mix(v.text, v.surface, 0.35) : mix(v.text, v.border, 0.35);
    t.roadPath = dark ? mix(v.surface, v.text, 0.08) : mix(v.surface, v.bg, 0.2);
    t.roadCase = dark ? mix(v.border, v.bg, 0.35) : mix(v.border, v.bg, 0.2);
    return t;
  }

  // Canvas patterns for the textured areas; redrawn (updateImage) on theme change.
  function patterns(t) {
    const a = t.a;
    return {
      "p-grass": { bg: a.grass, draw: (g) => { g.strokeStyle = a.grassMark; g.lineWidth = 1.2;
        for (const [x, y] of [[4, 6], [14, 20], [24, 9], [8, 26], [22, 28]]) {
          g.beginPath(); g.moveTo(x, y + 3); g.lineTo(x + 1.5, y); g.moveTo(x + 3, y + 3); g.lineTo(x + 2, y - 0.5); g.stroke(); } } },
      // Canopy seen from above: overlapping crowns, shaded bottom-right, lit top-left.
      "p-trees": { bg: a.canopy, draw: (g) => {
        for (const [x, y, r] of [[7, 7, 7], [23, 5, 6], [16, 18, 7.5], [3, 25, 6], [28, 24, 6.5], [-4, 7, 7], [16, -3, 5], [16, 34, 5]]) {
          g.fillStyle = a.crown1; g.beginPath(); g.arc(x + 1, y + 1.2, r, 0, 7); g.fill();
          g.fillStyle = a.crown2; g.beginPath(); g.arc(x, y, r - 0.8, 0, 7); g.fill();
          g.fillStyle = a.crown3; g.beginPath(); g.arc(x - r * 0.3, y - r * 0.3, r * 0.42, 0, 7); g.fill();
        } } },
      "p-pitch": { bg: a.pitch, draw: (g) => { g.fillStyle = a.pitchStripe; g.fillRect(0, 0, 16, 32); } },
      "p-water": { bg: a.water, draw: (g) => { g.strokeStyle = a.waterMark; g.lineWidth = 1.2;
        for (const y of [8, 24]) { g.beginPath(); g.moveTo(2, y);
          g.bezierCurveTo(8, y - 3, 10, y + 3, 16, y); g.bezierCurveTo(22, y - 3, 24, y + 3, 30, y); g.stroke(); } } },
      "p-farm": { bg: a.farm, draw: (g) => { g.strokeStyle = a.farmMark; g.lineWidth = 2;
        for (let i = -32; i < 32; i += 8) { g.beginPath(); g.moveTo(i, 32); g.lineTo(i + 32, 0); g.stroke(); } } },
      "p-parking": { bg: mix(t.surface, t.border, 0.25), draw: (g) => { g.strokeStyle = mix(t.surface, t.border, 0.55); g.lineWidth = 1;
        for (let i = -32; i < 32; i += 6) { g.beginPath(); g.moveTo(i, 0); g.lineTo(i + 32, 32); g.stroke(); } } },
      "p-construction": { bg: mix(t.bg, t.surface_alt, 0.6), draw: (g) => { g.strokeStyle = a.constr; g.lineWidth = 2.5;
        for (let i = -32; i < 32; i += 10) { g.beginPath(); g.moveTo(i, 32); g.lineTo(i + 32, 0); g.stroke(); } } },
      "p-bare": { bg: a.bare, draw: (g) => { g.fillStyle = a.bareMark;
        for (const [x, y] of [[5, 5], [19, 11], [11, 21], [27, 25], [3, 29]]) g.fillRect(x, y, 2, 2); } },
    };
  }

  function drawPattern(p) {
    const c = document.createElement("canvas");
    c.width = c.height = 64; // 32 css px at pixelRatio 2
    const g = c.getContext("2d");
    g.scale(2, 2);
    g.fillStyle = p.bg; g.fillRect(0, 0, 32, 32);
    p.draw(g);
    return g.getImageData(0, 0, 64, 64);
  }

  function addPattern(m, id) {
    const p = patterns(theme || readTheme())[id];
    if (!p || m.hasImage(id)) return;
    m.addImage(id, drawPattern(p), { pixelRatio: 2 });
  }

  // One tree crown, drawn once and placed by the "trees" layer (top view: shadow, crown, highlight).
  function treeImage(t) {
    const [sh, c1, c2, c3] = t.a.tree;
    const c = document.createElement("canvas"); c.width = c.height = 64;
    const g = c.getContext("2d");
    g.fillStyle = sh; g.beginPath(); g.ellipse(35, 37, 26, 24, 0, 0, 7); g.fill();
    g.fillStyle = c1; g.beginPath(); g.arc(31, 31, 26, 0, 7); g.fill();
    g.fillStyle = c2; g.beginPath(); g.arc(28, 28, 21, 0, 7); g.fill();
    g.fillStyle = c3; g.beginPath(); g.arc(22, 21, 10, 0, 7); g.fill();
    return g.getImageData(0, 0, 64, 64);
  }
  function addTreeIcon(m) {
    if (!m.hasImage("tree")) m.addImage("tree", treeImage(theme || readTheme()), { pixelRatio: 2 });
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
              out.push({ type: "Feature", properties: { s: 0.75 + rnd(i + 7, j) * 0.5 },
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
      if (g.type === "Point") at = g.coordinates;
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
    const buildingColor = ["match", ["get", "class"],
      "academic", mix(t.surface_alt, t.primary, t.dark ? 0.1 : 0.1),
      "food", mix(t.surface_alt, t.primary, t.dark ? 0.28 : 0.2),
      "shop", mix(t.surface_alt, t.primary, 0.14),
      "hostel", t.surface_alt,
      // Open auditorium: stone-coloured seating tiers, a darker stage.
      "tier", mix(t.surface, t.text, t.dark ? 0.16 : 0.06),
      "stage", a.courtAlt,
      "column", t.dark ? mix(t.surface, t.text, 0.45) : mix(t.border, t.text, 0.3),
      mix(t.surface_alt, t.bg, 0.35)];
    const roadColor = (cls, major, path, track, other) => ["match", ["get", "class"], "major", major, "track", track, "path", path, other];
    return {
      bg: { "background-color": t.land },
      campus: { "fill-color": t.campus },
      // The college boundary wall: solid, about 0.6 m thick, never thinner than 1.6 px.
      "campus-edge": { "line-color": t.wall, "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, px(0.6, 15, 1.6), 22, px(0.6, 22, 1.6)] },
      "road-centre": { "line-color": "#ffffff", "line-opacity": t.dark ? 0.55 : 0.85, "line-dasharray": [3, 3],
                       "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, 0.5, 22, px(0.15, 22, 0.5)] },
      // The main gate: a bold bar across the entrance (no pin: a primary
      // dot there read as someone's location).
      "gate-bar": { "line-color": t.primary, "line-width": ["interpolate", ["exponential", 2], ["zoom"], 15, px(2, 15, 3), 22, px(2, 22, 3)] },
      "area-other": { "fill-color": t.areaOther, "fill-outline-color": t.border },
      "area-trees-shadow": { "fill-color": a.treeShadow, "fill-opacity": a.treeShadowOp, "fill-translate": [2, 3] },
      "area-paved": { "fill-color": t.paved, "fill-outline-color": t.border },
      "area-court": { "fill-color": ["match", ["get", "sport"], "tennis", a.court, a.courtAlt] },
      "area-pitch-edge": { "line-color": a.pitchLine, "line-width": zw(0.5, 2) },
      "area-sports-edge": { "line-color": mix(t.border, t.primary, 0.3), "line-width": 1 },
      "walkway-glow": { "line-color": t.primary, "line-opacity": t.dark ? 0.3 : 0.2, "line-width": metresBy(5, 3), "line-blur": 2 },
      "road-case": { "line-color": roadColor("", t.roadMajorCase, t.roadCase, t.roadCase, t.roadCase), "line-width": metresBy(1.6, 1.6) },
      road: { "line-color": roadColor("", t.roadMajor, t.roadPath, mix(t.roadPath, t.border, 0.3), t.roadFill), "line-width": metresBy(0, 0.8) },
      "bridge-case": { "line-color": t.border, "line-width": metresBy(1.6, 2.5) },
      bridge: { "line-color": t.surface, "line-width": metresBy(0, 1.5) },
      outside: { "fill-color": t.land },
      "outside-edge": { "line-color": t.border, "line-width": 1.5 },
      trees: { "icon-opacity": ["interpolate", ["linear"], ["zoom"], 16.5, 0, 17.2, 1] },
      // `height` (metres) overrides levels for low structures such as seating tiers.
      buildings: { "fill-extrusion-color": buildingColor,
                   "fill-extrusion-height": ["coalesce", ["get", "height"], ["*", ["get", "levels"], 3.5]],
                   "fill-extrusion-opacity": 0.96, "fill-extrusion-vertical-gradient": true },
      // Canopies (kind "roof") floating over what they shelter: a faint membrane, solid ribs.
      roofs: { "fill-extrusion-color": t.dark ? mix(t.surface, t.text, 0.6) : "#ffffff",
               "fill-extrusion-base": ["coalesce", ["get", "base"], 6], "fill-extrusion-height": ["coalesce", ["get", "height"], 6.5],
               "fill-extrusion-opacity": t.dark ? 0.14 : 0.3, "fill-extrusion-vertical-gradient": false },
      "roof-ribs": { "fill-extrusion-color": t.dark ? mix(t.surface, t.text, 0.5) : mix(t.border, t.text, 0.25),
                     "fill-extrusion-base": ["coalesce", ["get", "base"], 6], "fill-extrusion-height": ["coalesce", ["get", "height"], 6.5],
                     "fill-extrusion-opacity": 0.95 },
      // Ground shadows, sun in the north-west: a near, darker one and a far,
      // fainter one so the edge looks soft. Offsets are metres on the ground.
      "building-shadow-far": { "fill-color": t.dark ? "#000000" : mix(t.text, "#000000", 0.4),
                               "fill-opacity": t.dark ? 0.22 : 0.08, "fill-translate": shadowBy(3, 4), "fill-antialias": false },
      "building-shadow": { "fill-color": t.dark ? "#000000" : mix(t.text, "#000000", 0.4),
                           "fill-opacity": t.dark ? 0.3 : 0.12, "fill-translate": shadowBy(1.2, 1.6), "fill-antialias": false },
      "building-outline": { "line-color": t.border, "line-width": 0.8, "line-opacity": t.dark ? 0.9 : 0.8 },
      "highlight-fill": { "fill-color": t.primary, "fill-opacity": 0.28 },
      highlight: { "fill-extrusion-color": mix(t.surface_alt, t.primary, 0.7),
                   "fill-extrusion-height": ["*", ["coalesce", ["get", "levels"], 0.3], 3.6],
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

  function style(geo, t) {
    t = t || readTheme();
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
      light: { anchor: "map", position: [1.15, 315, 40], intensity: 0.45, color: "#ffffff" },
      glyphs: "onm://fonts/{fontstack}/{range}.pbf",
      sources: {
        campus: { type: "geojson", data: geo, attribution: geo.attribution },
        me: { type: "geojson", data: EMPTY },
        trees: { type: "geojson", data: treePoints(geo) },
        labels: { type: "geojson", data: labelPoints(geo) },
        outside: { type: "geojson", data: outsideMask(geo) },
      },
      layers: [
        { id: "bg", type: "background", paint: P.bg },
        { id: "campus", type: "fill", source: "campus", filter: ["==", ["get", "kind"], "campus"], paint: P.campus },
        // Areas: textured by class; courts get a flat clay colour and a light edge.
        { id: "area-other", type: "fill", source: "campus",
          filter: ["all", ["==", ["get", "kind"], "area"], ["!", ["in", ["get", "class"],
            ["literal", ["park", "trees", "pitch", "water", "farm", "parking", "bare", "construction", "paved"]]]]],
          paint: P["area-other"] },
        // Canopy casts a soft shadow down-right, so tree cover reads as raised.
        { id: "area-trees-shadow", type: "fill", source: "campus", filter: area("trees"), paint: P["area-trees-shadow"] },
        ...[["park", "p-grass"], ["trees", "p-trees"], ["farm", "p-farm"], ["parking", "p-parking"],
            ["bare", "p-bare"], ["water", "p-water"], ["construction", "p-construction"]].map(([cls, img]) => (
          { id: `area-${cls}`, type: "fill", source: "campus", filter: area(cls), paint: { "fill-pattern": img } })),
        { id: "area-paved", type: "fill", source: "campus", filter: area("paved"), paint: P["area-paved"] },
        { id: "area-pitch", type: "fill", source: "campus", filter: ["all", area("pitch"), ["!", court]],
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
        // Individual trees inside canopy areas, from zoom 16.5 (~7 m crown, varied per tree).
        { id: "trees", type: "symbol", source: "trees", minzoom: 16.5,
          layout: {
            "icon-image": "tree", "icon-allow-overlap": true, "icon-ignore-placement": true,
            "icon-rotation-alignment": "map", "icon-pitch-alignment": "map",
            "icon-size": ["interpolate", ["exponential", 2], ["zoom"],
              16.5, ["*", ["get", "s"], 0.3], 20, ["*", ["get", "s"], 2.6]],
          },
          paint: P.trees },
        { id: "building-shadow-far", type: "fill", source: "campus", filter: isBuilding,
          paint: P["building-shadow-far"] },
        { id: "building-shadow", type: "fill", source: "campus", filter: isBuilding,
          paint: P["building-shadow"] },
        { id: "building-outline", type: "line", source: "campus", filter: isBuilding, paint: P["building-outline"] },
        { id: "buildings", type: "fill-extrusion", source: "campus", filter: isBuilding, paint: P.buildings },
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

  // Re-read the --c-* vars and repaint in place (no data reload).
  function setTheme() {
    if (!map || !map.isStyleLoaded()) { if (map) map.once("idle", setTheme); return; }
    const t = readTheme();
    const sameAsBefore = theme && JSON.stringify({ ...theme, a: 0 }) === JSON.stringify({ ...t, a: 0 });
    theme = t;
    if (sameAsBefore) return;
    for (const [id, props] of Object.entries(paints(t))) {
      if (!map.getLayer(id)) continue;
      for (const [k, v] of Object.entries(props)) map.setPaintProperty(id, k, v);
    }
    for (const [id, p] of Object.entries(patterns(t))) {
      if (map.hasImage(id)) map.updateImage(id, drawPattern(p));
    }
    if (map.hasImage("tree")) map.updateImage("tree", treeImage(t));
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

  // Tapping a zone selects it; empty map clears. Placement (simulated source) owns taps.
  function selectAt(point) {
    if (source === "sim") return;
    const layers = ["buildings", "area-other", "area-pitch", "area-court", "area-park", "area-farm", "area-parking",
      "area-construction", "area-bare", "area-paved"].filter((l) => map.getLayer(l));
    const hit = map.queryRenderedFeatures(point, { layers })
      .find((f) => f.properties && f.properties.id && f.properties.zone && f.properties.kind !== "campus");
    if (hit) {
      highlight(hit.properties.id);
      send({ kind: "select", id: hit.properties.id, name: hit.properties.name || null });
    } else {
      highlight(null);
      send({ kind: "select", id: null, name: null });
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
    const anchors = {};
    for (const f of labelPoints(geo).features) anchors[f.properties.id] = f.geometry.coordinates;
    for (const f of geo.features) {
      if (f.properties.zone && f.properties.kind !== "campus") {
        centroids[f.properties.id] = anchors[f.properties.id] || centroid(f.geometry);
        zoneInfo[f.properties.id] = { name: f.properties.name, bbox: ringBox(f.geometry) };
      }
    }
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
    map.on("styleimagemissing", (e) => (e.id === "tree" ? addTreeIcon(map) : addPattern(map, e.id)));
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
      collapseAttrib();
      map.once("idle", collapseAttrib);
      send({ kind: "ready" });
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
          highlight(zone);
          send({ kind: "select", id: zone, name: place || null });
        } else {
          map.easeTo({ center: at(list[0]), zoom: Math.max(map.getZoom(), 18.5), duration: dur(600) });
        }
      });
      friendMarkers.push(new maplibregl.Marker({ element: root, anchor: "bottom" }).setLngLat(at(list[0])).addTo(map));
    });
  }

  function stop() {
    if (watchId !== null) navigator.geolocation.clearWatch(watchId);
    watchId = null;
    for (const c of cleanup) c();
    cleanup = [];
    if (map) map.remove();
    map = null;
    friendMarkers = [];
    lastFriends = [];
    send = () => {};
  }

  return { start, highlight, flyToZone, flyToPoint, setFriends, recenter, resetView, stop, setSource, simFix, setTheme };
})();
