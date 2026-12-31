if(f.tell){
    // A closed gate drops the answer. A refresh of the same question keeps it.
    for(const r of rows)if(!r.enabled)r.told=null;else if(!r.pending&&!r.failed&&!r.empty)r.told=r.signature;
    f.tell(rows);
  }
  