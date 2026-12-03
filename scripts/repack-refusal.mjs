/** Compatibility refusals let a caller fall back to a full archive (exit 3). */
export class RepackRefused extends Error {
  constructor(reason) { super(`repack refused: ${reason}`); }
}
export function refuse(reason) { throw new RepackRefused(reason); }
