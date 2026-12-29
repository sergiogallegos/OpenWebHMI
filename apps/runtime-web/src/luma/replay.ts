import data from "../../../../examples/projects/luma-batch/traces.json";
import spec from "../../../../examples/projects/luma-batch/Luma_Batch.json";
import { prefix, type Entry } from "./mes";
export type Frame = Record<string, number | string | boolean>;
const cases = data as unknown as Record<
  string,
  { changes: Frame[]; events: Entry[] }
>;
export function replay(id: string) {
  const { changes, events } = cases[id];
  let last: Frame = {};
  const frames = changes.map((change) => (last = { ...last, ...change }));
  return {
    frames,
    record: (tick: number) =>
      prefix(
        events,
        Number(frames[tick]["MES.Received"]),
        String(frames[tick]["MES.RecordState"]),
        spec.recipe,
      ),
  };
}
