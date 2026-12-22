// Offline MapLibre custom layer. MapLibre owns the context, canvas and render loop.
window.opennetBuildings3d = function (geo, center, theme, onFailure, buildingTop) {
  const T = window.THREE;
  const buildings = geo.features.filter(f => f.properties.kind === "building");
  if (!buildings.length) return null;

  const origin = maplibregl.MercatorCoordinate.fromLngLat(center);
  const scale = origin.meterInMercatorCoordinateUnits();
  // Store float32 mesh vertices in local metres (east, north, up). Compose the
  // origin and projection on the CPU before sending the matrix to the GPU.
  const model = new T.Matrix4().makeScale(scale, -scale, scale);
  model.setPosition(origin.x, origin.y, origin.z);
  const camera = new T.Camera();
  const scene = new T.Scene();
  let renderer, material, geometry, map;
  let failed = false;

  function ringPath(path, ring) {
    for (const [i, coord] of ring.entries()) {
      const point = maplibregl.MercatorCoordinate.fromLngLat(coord);
      const x = (point.x - origin.x) / scale;
      const y = (origin.y - point.y) / scale;
      if (i === 0) path.moveTo(x, y);
      else path.lineTo(x, y);
    }
    return path;
  }

  function meshGeometry() {
    const pieces = [];
    try {
      for (const { properties, geometry: footprint } of buildings) {
        const polygons = footprint.type === "MultiPolygon" ? footprint.coordinates : [footprint.coordinates];
        const depth = buildingTop(properties);
        for (const [outer, ...holes] of polygons) {
          const shape = ringPath(new T.Shape(), outer);
          shape.holes = holes.map(ring => ringPath(new T.Path(), ring));
          pieces.push(new T.ExtrudeGeometry(shape, { depth, bevelEnabled: false }));
        }
      }
      return T.mergeGeometries(pieces);
    } finally {
      for (const part of pieces) part.dispose();
    }
  }

  function fail() {
    if (failed) return;
    failed = true;
    // Removing a style layer while the painter is traversing it is unsafe.
    queueMicrotask(onFailure);
  }

  return {
    id: "opennet-buildings-3d",
    type: "custom",
    minzoom: 16,
    renderingMode: "3d",
    onAdd(owner, gl) {
      map = owner;
      try {
        geometry = meshGeometry();
        if (!geometry) throw new Error("Empty building mesh");
        material = new T.MeshLambertMaterial({ color: theme.a.wall, side: T.DoubleSide });
        scene.add(new T.Mesh(geometry, material));
        scene.add(new T.AmbientLight("white", 1.4));
        const sun = new T.DirectionalLight("white", 1.8);
        sun.position.set(-1, 1, 2);
        scene.add(sun);
        renderer = new T.WebGLRenderer({ canvas: map.getCanvas(), context: gl });
        renderer.autoClear = false;
        renderer.debug.onShaderError = fail;
      } catch {
        fail();
      }
    },
    render(gl, args) {
      if (failed || map.getZoom() < this.minzoom || gl.isContextLost()) return;
      try {
        camera.projectionMatrix.fromArray(args.defaultProjectionData.mainMatrix).multiply(model);
        renderer.resetState();
        // MapLibre manages pixel ratio and resizes the shared drawing buffer.
        renderer.setViewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
        renderer.render(scene, camera);
      } catch {
        fail();
      }
    },
    setTheme(next) {
      if (material) material.color.set(next.a.wall);
    },
    onRemove() {
      geometry?.dispose();
      material?.dispose();
      renderer?.dispose();
      scene.clear();
    },
  };
};
