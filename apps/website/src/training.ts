export const training = [
  {
    id: "mesa",
    project: "mesa-compute",
    type: "Data center SCADA",
    name: "Mesa Compute",
    task: "Follow a pump trip across two liquid-cooled halls. Find when flow recovers and how long the plant runs without a spare.",
    investigate:
      "Choose Pump failover and open Cooling. Inspect P03 to see its request before proof. At 25 seconds compare header flow with standby availability. Use Events to reconstruct the sequence, then export your notes in System.",
    gateway:
      "An isolated CompactLogix replay delivered all 353 points over EtherNet/IP. The gateway observed flow recovery before standby capacity returned. Try the same incident locally with the simulator.",
    alt: "MC01 facility water, electrical paths and two simulated data halls",
  },
  {
    id: "arroyo",
    project: "arroyo-link",
    type: "Pipeline SCADA",
    name: "Arroyo Link",
    task: "Trace a refined-products transfer. Determine whether a frozen receiving total supports an inventory conclusion.",
    investigate:
      "Open Receipt at 25 seconds. Compare the meter sequence and sample age with the upstream flow. Find the gap in Trends. Resume playback in Shift and compare alarm recovery with the return of current readings.",
    gateway:
      "An isolated CompactLogix replay delivered 153 points over EtherNet/IP. The receiving sequence froze and resumed while the connection stayed up. This exercise makes no API conformity claim.",
    alt: "Transfer overview showing station measurements and the frozen receipt",
  },
  {
    id: "rio",
    project: "rio-claro",
    type: "Municipal water and wastewater",
    name: "Rio Claro",
    task: "Compare two independent treatment facilities and investigate a stale lift station reading while downstream flow changes.",
    investigate:
      "Open Lift in W11 at 50 seconds. Compare the last discharge of 45 L/s with the current 77 L/s at Headworks. Inspect the sequence and age before interpreting the difference. Step to 60 and 61 seconds to see recovery.",
    gateway:
      "The Rust Modbus TCP driver reads 139 holding registers from a local Python simulator. The M580 mapping is a proposal for synthetic training data.",
    alt: "Water and wastewater operations with independent source quality indicators",
  },
  {
    id: "luma",
    project: "luma-batch",
    type: "Batch manufacturing and MES",
    name: "Luma Batch",
    task: "Follow empty training cartons through inspection. Reconcile batch completion, delayed MES receipts and pending quality review.",
    investigate:
      "At 165 seconds B11 has finished with 94 acknowledgments outstanding. Drain to 188 seconds. Check the retry on MES, find the four rejected serials in Genealogy and export the received evidence in Record.",
    gateway:
      "The Rust OPC UA driver monitors 64 nodes. A separate REST client reads the SQLite-backed training record. Siemens S7-1500 mapping is proposed only. No product release or regulatory claim.",
    alt: "Synthetic batch desk showing execution, delivery, backlog and quality review",
  },
].map((kit) => ({
  ...kit,
  screen: "/screenshots/" + kit.id + "-overview.png",
  run: "/" + kit.id + "/" + (kit.id === "mesa" ? "" : "#investigate"),
  zip: "/downloads/" + kit.project + ".zip",
  guide: "/demo/#" + kit.id,
  guideLabel: kit.name + " deployment",
}));
