import palettes from "../../../../../packages/component-library/src/project-palettes.json";
import {
  catalogProfile,
  starterFilename,
} from "../../../../../examples/machine-profiles/catalog";

export function getStaticPaths() {
  return Object.keys(palettes).map((palette) => ({
    params: { file: starterFilename(palette, "light") },
    props: { palette },
  }));
}

export function GET({ props }: { props: { palette: string } }) {
  return new Response(
    JSON.stringify(catalogProfile(props.palette, "light"), null, 2),
    {
      headers: { "Content-Type": "application/json; charset=utf-8" },
    },
  );
}
