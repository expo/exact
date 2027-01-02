// Another tab called `reset`. Each send of this tab belongs to the last person: it fails once, and
// the page takes no later answer. An answer from before goes too, since only the tab that resets can
// set its mutations to `none`.
function $fenceSends() {
  let any = false;
  for (const [index, m] of mutations.entries()) {
    /*kept{*/if (keptMutationRows[m.base ?? index]) continue;
    /*}else{*//*}kept*/const sends = [...m.active/*queues{*/, ...m.waiting/*}else{*//*}queues*/];
    any ||= sends.length > 0 || m.value !== null;
    m.active = [];
    /*queues{*/m.waiting = [];
    m.next = Infinity;
    m.stalled = null;
    /*}else{*//*}queues*/for (const entry of sends) {
      /*owners{*/if (!observed(m, entry)) continue;
      /*}else{*//*}owners*//*shares{*/// A share sheet has no failure to report.
      if (entry.source === /*share*/) continue;
      /*}else{*//*}shares*/const code = typeof entry.source !== 'number' ? 'error' : entry.capability ? 'unknown' : 'offline';
      const failure = [code, 'Login changed', ''];
      /*queues{*/if (conclude(m, entry.number)) /*}else{*//*}queues*/m.failure = failure;
      /*handlers{*/recordReply(m, failure/*keys{*/, entry.key/*}else{*//*}keys*/);/*}else{*//*}handlers*/
    }
    if (m.value !== null) m.value = m.failure = null;
  }
  if (!any) return;
  // A refused turn releases nothing, so the requests end before it.
  release();
  // A guard that refuses in this turn sends no fence of its own.
  routeFenceBusy = true;
  try { turn(() => {}); } finally { routeFenceBusy = false; }
}
