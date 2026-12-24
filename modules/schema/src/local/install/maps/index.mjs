import maplibre from 'maplibre-gl';
import css from 'maplibre-gl/dist/maplibre-gl.css' with { type: 'text' };

function position({ latitude, longitude }) {
  if (Math.abs(latitude) > 90 || Math.abs(longitude) > 180) {
    throw Error('MapCoordinate needs latitude in [-90,90] and longitude in [-180,180]');
  }
  return [longitude, latitude];
}

function same(a, b) {
  return a?.[0] === b?.[0] && a?.[1] === b?.[1];
}

function keyed(items, read) {
  const result = new Map();
  for (const value of items ?? []) {
    const item = read(value);
    if (!item.id.trim() || result.has(item.id)) throw Error('Give each map item a unique id');
    result.set(item.id, item);
  }
  return result;
}

function overlay(item) {
  if (!item.id.trim()) throw Error('Give each overlay a nonempty id');
  const polygon = 'fillColor' in item;
  const points = item.coordinates.map(position);
  if (new Set(points.map(String)).size < (polygon ? 3 : 2)) {
    throw Error(polygon ? 'Give MapPolygon three distinct points' : 'Give MapPolyline two distinct points');
  }
  if (polygon && !same(points.at(-1), points[0])) points.push(points[0]);
  const hex = /^#[0-9a-f]{6}([0-9a-f]{2})?$/i;
  if (!hex.test(item.color) || (polygon && !hex.test(item.fillColor)) || item.width <= 0) {
    throw Error('Use #rrggbb or #rrggbbaa colors and a positive stroke width');
  }
  const geometry = polygon
    ? { type: 'Polygon', coordinates: [points] }
    : { type: 'LineString', coordinates: points };
  const id = 'exact-' + geometry.type + '-' + item.id;
  const layers = [];
  if (polygon) {
    layers.push({
      id: 'fill-' + id, type: 'fill', source: id,
      paint: { 'fill-color': item.fillColor },
    });
  }
  layers.push({
    id, type: 'line', source: id,
    paint: { 'line-color': item.color, 'line-width': item.width },
  });
  return { id, layers, points, data: { type: 'Feature', properties: {}, geometry } };
}

function overlaps(a, b) {
  return b.width && b.height && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
}

function keepFocus(map, button) {
  if (button && (button.inert || !button.isConnected)) map.getCanvas().focus({ preventScroll: true });
}

function watchLabels(map, labels) {
  // Required markers stay visible. Break ties by ID so reordering a list can't change a tap.
  labels.sort((a, b) => (b.priority ?? Infinity) - (a.priority ?? Infinity)
    || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const container = map.getContainer(), shadow = container.getRootNode();
  const corners = [...container.querySelectorAll('.maplibregl-ctrl-bottom-left, .maplibregl-ctrl-bottom-right')];
  function place() {
    const frame = container.getBoundingClientRect();
    // The corners end at the top of the app's card, including its safe inset.
    const kept = corners.map(node => node.getBoundingClientRect());
    const bottom = kept[0]?.bottom ?? frame.bottom;
    for (const label of labels) {
      const box = label.button.getBoundingClientRect();
      const covered = label.button.classList.contains('maplibregl-marker-covered');
      label.hide = label.priority != null && (covered || !box.width || !box.height ||
        box.left < frame.left || box.right > frame.right || box.top < frame.top || box.bottom > bottom ||
        kept.some(other => overlaps(box, other)));
      if (!label.hide && !covered) kept.push(box);
    }
    const focused = shadow.activeElement;
    for (const { button, hide } of labels) if (button.inert !== hide) button.inert = hide;
    keepFocus(map, focused);
  }

  // MapLibre can update a thousand markers in separate tasks. An initial
  // ResizeObserver notification lets us measure them together, after layout
  // and before paint, including moves in MapLibre's own animation frame.
  const size = new ResizeObserver(() => {
    size.unobserve(shadow.host);
    place();
  });
  const move = new MutationObserver(() => size.observe(shadow.host));
  for (const node of [container, shadow.host]) move.observe(node, { attributeFilter: ['style'] });
  const tapArea = { box: 'border-box' };
  for (const node of [container, ...corners]) size.observe(node, tapArea);
  for (const { button } of labels) {
    size.observe(button, tapArea);
    move.observe(button, { attributeFilter: ['style', 'class'] });
  }
  place();
  return () => {
    move.disconnect();
    size.disconnect();
  };
}

class MapView {
  constructor({ element, props, events }) {
    this.events = events;
    this.markers = new Map();
    this.host = element.ownerDocument.createElement('div');
    this.host.style.cssText = 'position:relative;height:100%';
    element.append(this.host);
    const root = this.host.attachShadow({ mode: 'open' });
    const style = element.ownerDocument.createElement('style');
    style.textContent = css + `
      button[data-placed] {
        min-width: 44px; min-height: 44px; max-width: min(12rem, 100%); padding: 2px 12px;
        overflow-wrap: anywhere; text-wrap: balance;
        font: 600 1rem/1.2 system-ui; cursor: pointer;
        color: ButtonText; background: ButtonFace; border: 1px solid; border-radius: 2rem;
      }
      button[data-placed]:active { color: HighlightText; background: Highlight; }
      button[data-placed]:focus-visible { outline: 3px solid Highlight; z-index: 1; }
      button[inert] { visibility: hidden; }
      .maplibregl-ctrl-attrib { line-height: calc(100% + 8px); }
      .maplibregl-ctrl-bottom-left, .maplibregl-ctrl-bottom-right {
        bottom: var(--map-bottom, 0px);
      }`;
    const container = element.ownerDocument.createElement('div');
    container.style.height = '100%';
    root.append(style, container);
    try {
      this.map = new maplibre.Map({ container });
      this.map.on('error', () => {
        if (this.styleState !== 'loading') return;
        this.styleState = 'failed';
        events.emit('unavailable', 'Check the map style URL and access to its resources');
      });
      this.map.on('style.load', () => {
        this.styleState = 'ready';
        this.draw();
      });
      this.setProps(props);
    } catch (error) {
      this.destroy();
      throw error;
    }
  }

  setProps({ styleUrl, center, zoomLevel, cameraPaddingBottom, polygons = [], polylines = [], markers, markerPlacements }) {
    const padding = cameraPaddingBottom ?? 0;
    let next, pins, overlays;
    try {
      if (!styleUrl.trim()) throw Error('Set styleUrl to a MapLibre style URL');
      if (zoomLevel < -2 || zoomLevel > 22) throw Error('Set zoomLevel between -2 and 22');
      if (!Number.isFinite(padding) || padding < 0) {
        throw Error('Set cameraPaddingBottom to a nonnegative distance in CSS pixels');
      }
      next = position(center);
      const placements = keyed(markerPlacements, item => {
        if (![item.offsetX, item.offsetY, item.collisionPriority ?? 0].every(Number.isFinite)) {
          throw Error('Set the marker offsets and collision priority to finite numbers');
        }
        return item;
      });
      pins = keyed(markers, ({ id, coordinate, label }) => {
        const p = placements.get(id);
        return {
          id, point: position(coordinate), title: label.trim() || id,
          priority: p?.collisionPriority, offset: p && [p.offsetX, p.offsetY],
        };
      });
      const ordered = [...polygons, ...polylines].sort((a, b) => a.zIndex - b.zIndex);
      overlays = keyed(ordered, overlay);
    } catch (error) {
      // Throwing retires the view. Only the first mount has no valid map to keep.
      if (!this.styleUrl) throw error;
      this.events.emit('unavailable', error.message);
      return;
    }
    if (this.styleUrl !== styleUrl) {
      this.map.setStyle(styleUrl, { diff: false });
      this.styleUrl = styleUrl;
      this.styleState = 'loading';
      this.drawn = new Map();
    }
    const camera = {};
    if (!same(this.center, next)) camera.center = next;
    if (this.zoom !== zoomLevel) camera.zoom = zoomLevel;
    if (padding !== (this.padding ?? 0)) {
      this.padding = padding;
      if (padding && !this.edge) this.watchEdge();
      if (!padding) this.stopWatching();
      this.pad(camera);
    }
    if (Object.keys(camera).length) this.map.jumpTo(camera);
    this.center = next;
    this.zoom = zoomLevel;
    this.overlays = overlays;
    if (this.styleState === 'ready') this.draw();
    const focused = this.host.shadowRoot.activeElement;
    this.setMarkers(pins);
    keepFocus(this.map, focused);
  }

  get safeBottom() {
    // The observed strip includes one extra pixel for fractional window edges.
    return Math.max(0, (this.edge?.offsetHeight ?? 0) - 1);
  }

  pad(camera) {
    const { bottom, height } = this.host.getBoundingClientRect();
    const gap = this.host.ownerDocument.defaultView.innerHeight - bottom;
    const overlap = gap <= -1 ? 0 : Math.max(0, this.safeBottom - Math.max(0, gap));
    const inset = Math.min(this.padding + overlap, Math.max(0, height - 1));
    if (inset === this.inset) return;
    this.inset = inset;
    this.host.style.setProperty('--map-bottom', inset + 'px');
    camera.padding = { bottom: inset };
  }

  watchEdge() {
    const edge = this.edge = this.host.ownerDocument.createElement('div');
    edge.style.cssText = 'position:absolute;bottom:0;width:100%;height:calc(env(safe-area-inset-bottom,0px) + 1px);visibility:hidden';
    this.host.shadowRoot.append(edge);
    const refresh = () => {
      if (this.edge !== edge) return;
      const camera = {};
      this.pad(camera);
      if (camera.padding) this.map.jumpTo(camera);
    };
    let previous = 0;
    this.resize = new ResizeObserver(() => {
      if (this.edge !== edge) return;
      refresh();
      const safe = this.safeBottom;
      // Look past clipping parents by one map height. scrollMargin also
      // expands the window, so pull its bottom back to the safe edge.
      const reach = 'scrollMargin' in IntersectionObserver.prototype ? this.host.offsetHeight : 0;
      const rootMargin = safe && `${reach}px 0px -${safe + reach}px`;
      if (rootMargin === previous) return;
      previous = rootMargin;
      this.listeners?.abort();
      this.moves?.disconnect();
      if (safe) {
        // A clipped strip can stay outside the observer during a scroll or resize.
        const viewport = edge.ownerDocument.defaultView;
        this.listeners = new AbortController();
        const { signal } = this.listeners;
        viewport.addEventListener('scroll', refresh, { capture: true, signal });
        viewport.addEventListener('resize', refresh, { signal });
        // A sibling can move the map without resizing it. Observe the first
        // fraction of a pixel past the window boundary and each pixel inside.
        const height = safe + 1;
        this.moves = new IntersectionObserver(refresh, {
          rootMargin, scrollMargin: `0px 0px ${reach}px`,
          threshold: [Number.EPSILON, ...Array.from({ length: height }, (_, i) => (i + 1) / height)],
        });
        this.moves.observe(edge);
      }
    });
    this.resize.observe(edge);
    this.resize.observe(this.host);
  }

  stopWatching() {
    this.listeners?.abort();
    this.moves?.disconnect();
    this.resize?.disconnect();
    this.edge?.remove();
    this.edge = this.moves = this.resize = this.listeners = null;
  }

  setMarkers(pins) {
    this.stopLabels?.();
    for (const [id, { button, pin }] of this.markers) {
      if (pins.has(id)) continue;
      button.onclick = null;
      pin.remove();
    }
    let ranked = false;
    for (const [id, row] of pins) {
      const { point, offset, title, priority } = row, old = this.markers.get(id);
      const button = old?.button ?? this.host.ownerDocument.createElement('button');
      if (title !== old?.title) {
        button.textContent = title;
        button.setAttribute('aria-label', title);
      }
      if (offset || old?.offset) button.toggleAttribute('data-placed', !!offset);
      if (old?.hide && priority == null) button.inert = false;
      row.button = button;
      if (old) {
        row.pin = old.pin;
        if (!same(old.point, point)) row.pin.setLngLat(point);
        if (!same(old.offset, offset)) row.pin.setOffset(offset ?? [0, 0]);
      } else {
        button.type = 'button';
        button.onclick = () => {
          if (!button.inert) this.events.emit('markerpress', id);
        };
        row.pin = new maplibre.Marker({ element: button, offset }).setLngLat(point).addTo(this.map);
      }
      ranked ||= priority != null;
    }
    this.markers = pins;
    this.stopLabels = ranked ? watchLabels(this.map, [...pins.values()]) : null;
  }

  draw() {
    const map = this.map;
    for (const [id, old] of this.drawn) {
      if (this.overlays.has(id)) continue;
      for (const layer of old.layers) map.removeLayer(layer.id);
      map.removeSource(id);
      this.drawn.delete(id);
    }
    // New layers go on top. Once the orders diverge, append the remaining
    // retained layers in paint order too, keeping each fill under its stroke.
    const order = this.drawn.keys();
    let reorder = false;
    for (const [id, { data, layers, points }] of this.overlays) {
      const old = this.drawn.get(id);
      reorder ||= order.next().value !== id;
      if (!old) {
        map.addSource(id, { type: 'geojson', data });
        for (const layer of layers) map.addLayer(layer);
      } else {
        if (points.length !== old.points.length || points.some((p, i) => !same(p, old.points[i]))) {
          map.getSource(id).setData(data);
        }
        for (const [index, layer] of layers.entries()) {
          for (const [key, value] of Object.entries(layer.paint)) {
            if (value !== old.layers[index].paint[key]) map.setPaintProperty(layer.id, key, value);
          }
        }
        if (reorder) for (const layer of layers) map.moveLayer(layer.id);
      }
    }
    this.drawn = this.overlays;
  }

  destroy() {
    this.stopWatching();
    this.setMarkers(new Map());
    this.map?.remove();
    this.host.remove();
  }
}

export const roster = { 'map-view': { view: MapView } };
