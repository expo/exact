// End the old sends before the reset turn. Even a refused turn must not restore their tickets.
function $fenceSends(/*saves{*/waiting/*}else{*//*}saves*/) {
  /*refresh{*/const refresh = [];
  /*}else{*//*}refresh*/for (const [index, m] of mutations.entries()) {
    /*kept{*/if (keptMutationRows[m.base ?? index]) continue;
    /*}else{*//*}kept*/// A mounted component keeps its own slot until it leaves.
    /*owners{*/if (m.retired === undefined) /*}else{*//*}owners*/m.value = null;
    m.due = Infinity;
    /*handlers{*/if (m.completed) m.completed = [];
    /*}else{*//*}handlers*/const sends = [/*saves{*/...m.fenced ?? [], /*}else{*//*}saves*/...m.active/*queues{*/, ...m.waiting ?? []/*}else{*//*}queues*/];
    if (!sends.length) continue;
    m.active = [];
    /*queues{*/m.waiting = [];
    m.next = Infinity;
    m.stalled = null;
    /*}else{*//*}queues*//*saves{*/m.fenced = waiting ? sends : null;
    if (waiting) continue;
    /*}else{*//*}saves*//*refresh{*/if (m.refresh.length) refresh.push(index);
    /*}else{*//*}refresh*/for (const entry of sends) {
      /*owners{*/if (!observed(m, entry)) continue;
      /*}else{*//*}owners*//*shares{*/// A share sheet has no failure to report.
      if (entry.source === /*share*/) continue;
      /*}else{*//*}shares*/const code = typeof entry.source !== 'number' ? 'error' : entry.capability ? 'unknown' : 'offline';
      const failure = [code, 'Login changed', ''];
      /*queues{*/if (conclude(m, entry.number)) /*}else{*//*}queues*/m.failure = failure;
      /*handlers{*/recordReply(m, failure/*keys{*/, entry.key/*}else{*//*}keys*/);/*}else{*//*}handlers*/
    }
  }
  release();
  /*refresh{*/return () => refresh.forEach(reconcile);/*}else{*//*}refresh*/
}
