const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

/** The spans of a run in order. An error names the run and the span, not the text. */
function ordered({ id, base, spans }) {
  const edges = new Set([base.length]);
  for (const { index } of graphemes.segment(base)) edges.add(index);
  let last = 0;
  return [...spans].sort((a, b) => a.start - b.start).map(span => {
    const { start, end } = span;
    if (start < last || end <= start || !edges.has(start) || !edges.has(end)) {
      throw Error(`Span "${span.id}" of run "${id}" covers ${start} to ${end}. Give each span whole characters of the base, in UTF-16 offsets, without overlap`);
    }
    last = end;
    return span;
  });
}

class ReadingText {
  constructor({ element, props, events }) {
    this.document = element.ownerDocument;
    this.events = events;
    this.root = this.document.createElement('p');
    this.root.style.cssText = 'margin:0;-webkit-user-select:text;user-select:text';
    this.setProps(props);
    element.append(this.root);
  }

  setProps({ runs, revealed, scale = 0.5 }) {
    if (!(scale > 0 && scale <= 1)) throw Error('Give scale a number above 0 and up to 1');
    // Replacing the text would drop the selection, so a reveal only changes how the readings look.
    const text = JSON.stringify(runs);
    if (this.text !== text) {
      const readings = [];
      this.root.replaceChildren(...runs.map(run => this.run(run, readings)));
      this.readings = readings;
      this.text = text;
    }
    for (const [id, rt] of this.readings) {
      rt.style.fontSize = scale + 'em';
      // A hidden box keeps its place in the line and leaves the accessibility tree.
      rt.style.visibility = revealed.includes(id) ? 'visible' : 'hidden';
    }
  }

  run(run, readings) {
    const { id, base, reading } = run;
    const node = this.document.createElement(reading ? 'ruby' : 'span');
    let at = 0;
    for (const span of ordered(run)) {
      node.append(base.slice(at, span.start), this.part(span.id, base.slice(span.start, span.end)));
      at = span.end;
    }
    node.append(base.slice(at));
    if (reading) {
      const rt = this.document.createElement('rt');
      rt.textContent = reading;
      // A selection and its copy hold the base text alone.
      rt.style.cssText = '-webkit-user-select:none;user-select:none';
      node.append(rt);
      readings.push([id, rt]);
    }
    return node;
  }

  /** A `button` element would cut the selection, so this is text with the role of one. */
  part(id, text) {
    const part = this.document.createElement('span');
    part.textContent = text;
    part.setAttribute('role', 'button');
    part.tabIndex = 0;
    part.style.cursor = 'pointer';
    const selected = () => {
      const selection = this.document.getSelection();
      return !selection.isCollapsed && selection.containsNode(part, true) ? String(selection) : '';
    };
    let before = '';
    part.onmousedown = () => {
      before = selected();
      // Chrome starts no selection when the press moves the focus here from the text that holds the caret.
      part.removeAttribute('tabindex');
      setTimeout(() => { part.tabIndex = 0; });
    };
    part.onclick = () => {
      // The click that ends a drag or a double click has selected text. A click in an older selection has not.
      const now = selected();
      if (!now || now === before) this.events.emit('activated', id);
      before = now;
    };
    part.onkeydown = event => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      event.preventDefault();
      if (!event.repeat) this.events.emit('activated', id);
    };
    return part;
  }

  destroy() {
    this.root.remove();
  }
}

export const roster = { 'reading-text': { view: ReadingText } };
