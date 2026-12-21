import palettes from "../../../../../packages/component-library/src/project-palettes.json";
import {
  catalogProfile,
  starterFilename,
} from "../../../../../examples/machine-profiles/catalog";

export function getStaticPaths() {
  return Object.keys(palettes).flatMap((palette) =>
    (["light", "dark"] as const).map((mode) => ({
      params: { file: starterFilename(palette, mode) },
      props: { palette, mode },
    })),
  );
}

export function GET({
  props,
}: {
  props: { palette: string; mode: "light" | "dark" };
}) {
  return new Response(
    JSON.stringify(catalogProfile(props.palette, props.mode), null, 2),
    {
      headers: { "Content-Type": "application/json; charset=utf-8" },
    },
  );
}
