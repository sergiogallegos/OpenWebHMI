/** The MES inbox owns serials and genealogy. Process samples never create these records. */
export const watermark = "TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE";
export interface Order {
  order_id: string;
  batch_id: string;
  scenario: string;
  planned: number;
  product: string;
  recipe: string;
  revision: number;
  lots: Record<string, string>;
}
export interface Entry {
  batch: string;
  order: string;
  id: string;
  kind: string;
  sequence: number;
  tick: number;
  data: Record<string, unknown>;
}
export interface RecordFile {
  training: boolean;
  order: Order;
  delivery: string;
  events: Entry[];
  received_items: number;
  accepted: number;
  rejected: number;
  report: Record<string, unknown> | null;
  master_recipe: unknown;
  disposition: string;
}
export interface Receipt {
  run: string;
  record: RecordFile;
}
export function prefix(
  events: Entry[],
  received: number,
  delivery: string,
  master: unknown,
): RecordFile {
  if (!Number.isInteger(received) || received < 1 || received > events.length)
    throw Error("Invalid cursor");
  const visible = events.slice(0, received);
  const items = visible.filter((e) => e.kind === "ITEM");
  const accepted = items.filter((e) => e.data.result === "ACCEPT").length;
  return {
    training: true,
    order: visible[0].data as unknown as Order,
    events: visible,
    received_items: items.length,
    accepted,
    rejected: items.length - accepted,
    delivery,
    report: visible.find((e) => e.kind === "REPORT")?.data ?? null,
    master_recipe: master,
    disposition: "TRAINING ONLY - NO RELEASE",
  };
}
// Python serializes persisted events with sorted keys. HTTP objects need not preserve that order.
function canonical(value: unknown) {
  return JSON.stringify(value, (_key, item) =>
    item && typeof item === "object" && !Array.isArray(item)
      ? Object.fromEntries(
          Object.keys(item)
            .sort()
            .map((key) => [key, item[key]]),
        )
      : item,
  );
}
export function validate(receipt: Receipt, prior?: Receipt) {
  const { run, record } = receipt;
  if (
    !run ||
    record.training !== true ||
    !record.order ||
    record.events.length > 500
  )
    throw Error("Invalid training record");
  const { order, events } = record;
  const reports = events.filter((event) => event.kind === "REPORT");
  if (
    events[0]?.kind !== "ORDER" ||
    canonical(events[0].data) !== canonical(order) ||
    reports.length > 1 ||
    canonical(reports[0]?.data ?? null) !== canonical(record.report)
  )
    throw Error("Order or report conflicts with inbox");
  const previous = prior?.run === run ? prior.record.events : [];
  if (previous.length > events.length) throw Error("Cursor regression");
  const serials = new Set<string>(),
    ids = new Set<string>();
  let accepted = 0;
  for (const [index, event] of events.entries()) {
    if (
      event.order !== order.order_id ||
      event.batch !== order.batch_id ||
      event.sequence !== index + 1 ||
      !Number.isInteger(event.tick) ||
      event.tick < (events[index - 1]?.tick ?? 0) ||
      event.tick > 210 ||
      event.id !==
        order.batch_id + ":" + String(event.sequence).padStart(4, "0") ||
      (index > 0 && event.kind === "ORDER") ||
      ids.has(event.id) ||
      (previous[index] && canonical(event) !== canonical(previous[index]))
    )
      throw Error("Conflicting event or sequence");
    ids.add(event.id);
    if (event.kind !== "ITEM") continue;
    const { serial, lots, result } = event.data;
    if (
      typeof serial !== "string" ||
      serials.has(serial) ||
      !["ACCEPT", "REJECT"].includes(String(result))
    )
      throw Error("Invalid serial");
    if (
      Object.entries(order.lots).some(
        ([key, value]) => (lots as Record<string, string>)?.[key] !== value,
      )
    )
      throw Error("Lot mismatch");
    serials.add(serial);
    if (result === "ACCEPT") accepted++;
  }
  if (
    record.received_items !== serials.size ||
    record.accepted !== accepted ||
    record.rejected !== serials.size - accepted ||
    (record.report &&
      (record.report.accepted !== accepted ||
        record.report.rejected !== record.rejected ||
        serials.size !== order.planned ||
        record.report.processed !== serials.size ||
        events.at(-1)?.kind !== "REPORT"))
  )
    throw Error("Count mismatch");
  return receipt;
}
export async function readRecord(prior?: Receipt) {
  const response = await fetch("/mes/record", {
    cache: "no-store",
    redirect: "error",
    signal: AbortSignal.timeout(3000),
  });
  if (!response.ok) throw Error("MES unavailable");
  return validate(await response.json(), prior);
}
