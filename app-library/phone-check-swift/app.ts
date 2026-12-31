import { summarizeDirect, pingDirect, greetDirect, checkDirectErr } from "exact:app";
import { table } from "exact:table";

export function checkDirect(least: number): string {
  const orders = table.Order([
    { price: 20, quantity: 3, active: true, name: "cheap" },
    { price: 55, quantity: 2, active: true, name: "alpha" },
    { price: 80, quantity: 1, active: false, name: "off" },
    { price: 60, quantity: 3, active: true, name: "beta" },
  ]);
  const out = summarizeDirect(orders, least);
  const voidVal = pingDirect(3);
  const g1 = greetDirect("héllo");
  const g2 = greetDirect("");
  let caught = false;
  try {
    checkDirectErr(-1);
  } catch {
    caught = true;
  }
  if (
    out.amount !== 290 ||
    out.count !== 2 ||
    voidVal !== undefined ||
    g1 !== "hi:héllo" ||
    g2 !== "" ||
    !caught
  ) {
    return `WRONG: amount=${out.amount} count=${out.count} void=${typeof voidVal} g1=${g1} g2len=${g2.length} caught=${caught}`;
  }
  return `amount=${out.amount} count=${out.count} void=ok greet=${g1} err=${caught}`;
}
