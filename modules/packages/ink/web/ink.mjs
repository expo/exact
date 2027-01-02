const svg = 'http://www.w3.org/2000/svg';
const unit = n => Math.min(1, Math.max(0, n));
const rgb = value => /^#[0-9a-f]{6}$/i.test(value) ? value : '#000000';

function sameDrawing(a, b) {
  return a === b || (a?.length === b.length && a.every((stroke, i) => {
    const other = b[i];
    return stroke.color === other.color && stroke.tool === other.tool && stroke.width === other.width
      && stroke.points.length === other.points.length
      && stroke.points.every(({ x, y }, j) => x === other.points[j].x && y === other.points[j].y);
  }));
}

class Pad {
  constructor({ element, props, events }) {
    this.events = events;
    this.pending = [];
    const doc = element.ownerDocument;
    const pad = this.pad = doc.createElementNS(svg, 'svg');
    pad.style.cssText = 'display:block;width:100%;height:100%;touch-action:none;user-select:none';
    pad.setAttribute('viewBox', '0 0 1 1');
    pad.setAttribute('preserveAspectRatio', 'none');
    element.append(pad);
    this.setProps(props);
    pad.onpointerdown = e => {
      if (this.active || e.button !== 0 || (this.penOnly && e.pointerType !== 'pen')) return;
      pad.setPointerCapture(e.pointerId);
      const stroke = { ...this.style, points: [] };
      this.active = { id: e.pointerId, stroke, line: this.draw(stroke) };
      this.sample(e);
      events.emit('strokeBegan', this.strokes.length);
    };
    pad.onpointermove = e => this.sample(e);
    pad.onpointerup = e => {
      if (this.active?.id !== e.pointerId) return;
      this.sample(e);
      const { stroke } = this.active;
      if (!stroke.points.length) return this.cancel();
      this.active = null;
      this.publish('strokeEnded', [...this.strokes, stroke]);
    };
    pad.onlostpointercapture = pad.onpointercancel = e => {
      if (this.active?.id === e.pointerId) this.cancel();
    };
    this.hide = () => { if (doc.hidden) this.cancel(); };
    doc.addEventListener('visibilitychange', this.hide);
  }

  sample(e) {
    if (this.active?.id !== e.pointerId) return;
    const { left, top, width, height } = this.pad.getBoundingClientRect();
    if (!width || !height) return;
    const { stroke, line } = this.active;
    for (const event of [...(e.getCoalescedEvents?.() ?? []), e]) {
      const x = unit((event.clientX - left) / width);
      const y = unit((event.clientY - top) / height);
      const last = stroke.points.at(-1);
      if (last?.x === x && last.y === y) continue;
      stroke.points.push({ x, y });
      this.append(line, x, y);
    }
  }

  append(line, x, y) {
    const point = this.pad.createSVGPoint();
    point.x = x;
    point.y = y;
    // A zero-length segment with round caps paints a tap.
    if (!line.points.length) line.points.appendItem(point);
    line.points.appendItem(point);
  }

  draw({ color, width, tool, points }) {
    const line = this.pad.ownerDocument.createElementNS(svg, 'polyline');
    line.style.cssText = 'fill:none;stroke-linecap:round;stroke-linejoin:round;vector-effect:non-scaling-stroke';
    line.style.stroke = rgb(color);
    line.style.strokeWidth = Math.max(0.1, width);
    line.style.opacity = tool === 'marker' ? 0.4 : tool === 'pencil' ? 0.75 : 1;
    for (const { x, y } of points) this.append(line, x, y);
    this.pad.append(line);
    return line;
  }

  publish(event, strokes) {
    this.strokes = strokes;
    // Consecutive completions are prefixes of one drawing. An edit starts a new range.
    if (event === 'strokeEnded' && this.pending.length) this.pending.at(-1).strokes = strokes;
    else this.pending.push({first: strokes.length, strokes});
    this.events.emit(event, { strokes, count: strokes.length });
  }

  acknowledge(strokes) {
    const n = strokes.length;
    const index = this.pending.findIndex(p =>
      n >= p.first && sameDrawing(strokes, p.strokes.slice(0, n)));
    if (index < 0) {
      this.pending = [];
      return false;
    }
    this.pending.splice(0, index);
    if (n === this.pending[0].strokes.length) this.pending.shift();
    else this.pending[0].first = n + 1;
    return true;
  }

  setProps(props) {
    const { strokes, inkColor, inkWidth, tool, drawingPolicy } = props;
    this.style = { color: rgb(inkColor), width: Math.max(0.1, inkWidth ?? 3), tool: tool ?? 'pen' };
    this.penOnly = drawingPolicy === 'pencilOnly';
    const changed = key => this.props && props[key] !== this.props[key];
    const clear = changed('clearVersion');
    const undo = changed('undoVersion');
    const recolor = changed('recolorVersion');
    const edited = clear || undo || recolor;
    let next = this.strokes;
    if (!sameDrawing(this.props?.strokes, strokes) && !this.acknowledge(strokes)) {
      next = strokes.filter(s => s.points.length).map(s => ({ ...s, color: rgb(s.color) }));
    }
    if (clear) next = [];
    if (undo) next = next.slice(0, -1);
    if (recolor) next = next.map(s => ({ ...s, color: this.style.color }));
    this.props = props;
    if (!edited && sameDrawing(this.strokes, next)) return;
    this.cancel();
    this.pad.replaceChildren();
    this.strokes = next;
    for (const stroke of next) this.draw(stroke);
    if (edited) this.publish('edited', next);
  }

  cancel() {
    if (this.active) {
      if (this.pad.hasPointerCapture(this.active.id)) this.pad.releasePointerCapture(this.active.id);
      this.active.line.remove();
    }
    this.active = null;
  }

  destroy() {
    this.cancel();
    this.pad.ownerDocument.removeEventListener('visibilitychange', this.hide);
    this.pad.remove();
  }
}

export const roster = { 'ink-canvas': { view: Pad } };
