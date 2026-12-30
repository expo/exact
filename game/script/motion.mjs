// Shakes of the phone, in the page of a game with a control that names one.
import { recognizer, watch } from '../web/shake.mjs';

/** Calls `found` once a shake while `active`, until `signal` ends. Its `update` reads `active` again. */
export default (canvas, found, signal, active) => {
  const shaken = watch(recognizer, found, signal, active);
  shaken.want(true);
  // Until a press on the page allowed it, Safari sends no motion, and Chromium may send one empty sample, as it does
  // where there is no sensor. So a computer, which has none, is told by its lack of a touch screen.
  if (!globalThis.DeviceMotionEvent?.requestPermission || !navigator.maxTouchPoints) return shaken;
  shaken.sampling().then(sampled => {
    if (sampled || signal.aborted) return;
    const allow = document.createElement('button');
    allow.textContent = 'Allow shake';
    allow.style.cssText = 'position:fixed;left:12px;top:12px;padding:10px 14px;border-radius:20px;background:#0009;border:2px solid #fff9;color:#fff;font:600 15px system-ui;z-index:1';
    allow.addEventListener('click', () => { shaken.allow().catch(error => console.error(error)); allow.remove(); canvas.focus(); });
    signal.addEventListener('abort', () => allow.remove());
    document.body.append(allow);
  });
  return shaken;
};
