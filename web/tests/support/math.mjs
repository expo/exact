import assert from 'node:assert/strict';
import {cdpBrowser} from '../../../tools/browser/launch.mjs';

const [html, expected] = process.argv.slice(2);
const rows = Buffer.from(await Bun.stdin.arrayBuffer());
if (!process.env.CHROME && process.platform === 'darwin')
  process.env.CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const browser = await cdpBrowser();
try {
  const {sessionId} = await browser.page();
  async function evaluate(expression) {
    const {result, exceptionDetails} = await browser.cdp.send('Runtime.evaluate',
      {expression, returnByValue: true}, sessionId);
    if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }
  // Expose just the two published entry points from the page's own closure.
  const page = html.replace('function $sin(', 'window.trig=[$sin,$cos];function $sin(');
  await evaluate(`document.open();document.write(${JSON.stringify(page)});document.close()`);
  const value = 'document.querySelector(\'[data-testid="value"]\').textContent';
  assert.equal(await evaluate(value), expected);
  // Refusing a NaN write must preserve both the text and the state the next press reads.
  assert.equal(await evaluate(`document.querySelectorAll('button')[1].click();${value}`), expected);
  for (const text of ['-' + expected, expected])
    assert.equal(await evaluate(`document.querySelector('button').click();${value}`), text);

  function compare(encoded) {
    const values = new Float64Array(Uint8Array.fromBase64(encoded).buffer);
    const [sin, cos] = window.trig;
    let seed = 0;
    for (let i = 0; i < values.length; i += 4) {
      const x = values[i];
      for (const [j, actual] of [sin(x), cos(x), Math.sqrt(x)].entries()) {
        const wanted = values[i + 1 + j];
        if (!Object.is(actual, wanted))
          throw Error(`${['sin','cos','sqrt'][j]}(${x}) gave ${actual}, expected ${wanted}`);
      }
      if (!Object.is(Math.sin(x), values[i + 1])) seed++;
    }
    return seed;
  }
  let differences = 0;
  const batch = 32 * 32768;
  for (let i = 0; i < rows.length; i += batch) {
    const encoded = rows.subarray(i, i + batch).toString('base64');
    differences += await evaluate(`(${compare})('${encoded}')`);
  }
  assert(differences > 0, 'the Math.sin seed must differ');
  console.log((await browser.cdp.send('Browser.getVersion')).product,
    rows.length / 32, 'arguments matched, Math.sin differed on', differences, 'sin(2.5)', expected);
} finally {
  await browser.close();
}
