import contract from "../../../../examples/projects/automated-cell-1/rockwell-tags.csv?raw";

export function GET() {
  return new Response(contract, {
    headers: {
      "Content-Type": "text/csv; charset=utf-8",
      "Content-Disposition": 'attachment; filename="rockwell-tags.csv"',
    },
  });
}
