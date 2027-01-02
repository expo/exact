const literal = JSON.stringify;

// Read the actual background layers before testing pixels on the focused paint fixtures.
export async function lines(tab, selector) {
  return tab.evaluate(`[...document.querySelectorAll(${literal(selector)})].map(e=>{
    const s=getComputedStyle(e);
    if (!s.backgroundImage.startsWith('linear-gradient(')) return null;
    const b=e.getBoundingClientRect(), [left,right,top,bottom]=[
      s.borderLeftWidth,s.borderRightWidth,s.borderTopWidth,s.borderBottomWidth].map(parseFloat);
    const [width,height]=s.backgroundSize.split(',')[0].match(/^(.+) ([^ ]+)$/).slice(1);
    const dx=parseFloat(s.paddingLeft), dy=parseFloat(s.paddingTop);
    const cw=b.width-left-right-dx-parseFloat(s.paddingRight);
    const ch=b.height-top-bottom-dy-parseFloat(s.paddingBottom);
    const offset=(text,extent)=>{
      const tokens=text.split(',')[0].match(/[+-]?\\s*[\\d.]+(?:%|px)/g)??[];
      return tokens.reduce((sum,token)=>{
        const part=token.replace(/\\s/g,'');
        return sum+parseFloat(part)*(part.endsWith('%')?extent/100:1);
      },0);
    };
    const w=offset(width,cw), h=parseFloat(height);
    const x=b.x+left+dx+offset(s.backgroundPositionX,cw-w);
    const y=b.y+top+dy+offset(s.backgroundPositionY,ch-h);
    const start=Math.max(x,b.x+left), end=Math.min(x+w,b.right-right);
    return [start,y,end-start,h];
  })`);
}

export function rowReadings(selector) {
  const rect = e => {
    const { x, y, width, height } = e.getBoundingClientRect();
    return [x, y, width, height];
  };
  return [...document.querySelectorAll(selector)].map(e => {
    const s = getComputedStyle(e), section = e.closest('section');
    return {
      box: rect(e), id: e.dataset.testid, text: e.textContent,
      card: [...section.parentElement.children].indexOf(section),
      hidden: s.display === 'none', padding: parseFloat(s.paddingInlineStart),
      left: parseFloat(s.borderLeftWidth), right: parseFloat(s.borderRightWidth),
      bottom: parseFloat(s.borderBottomWidth), dir: s.direction,
      ink: s.backgroundImage,
    };
  });
}

export function expectedLine(reading, inset) {
  const { box: [x, y, w, h], left, right, bottom, dir } = reading;
  return [x + left + (dir === 'rtl' ? 0 : inset), y + h - bottom - 1, w - left - right - inset, 1];
}

export function checkLines(readings, actual, expected, name) {
  const errors = [];
  for (let i = 0; i < readings.length; i++) {
    const r = readings[i];
    const want = expected(r, i);
    const got = actual[i];
    if (!!got !== !!want || got && got.some((value, axis) => Math.abs(value - want[axis]) > 0.1)) {
      const why = actual[i] && !want ? 'unexpected separator' : !actual[i] ? 'missing separator' : 'separator geometry';
      errors.push(`${why} at ${name} row ${i} ${r.id}: got ${literal(actual[i])}, expected ${literal(want)}`);
    }
  }
  return errors;
}
