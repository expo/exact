function clockInterval(ms) {
  if (!Number.isInteger(ms) || ms < 1 || ms > 4294967295)
    throw Error('TaskInterval: use a whole interval from 1 to 4294967295 ms');
  return ms;
}
