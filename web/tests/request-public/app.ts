type Detail = {title: string};
type Size = {width: number, unit: string, note: string | null};

/** A host answers with another title, so a page shows which of them it asked. */
export async function lookup(id: string): Promise<Detail> {
  return {title: `Browser ${id}`};
}

export async function price(id: string, size: Size): Promise<number> {
  return size.width + id.length;
}
