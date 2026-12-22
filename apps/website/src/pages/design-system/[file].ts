import type { APIRoute } from "astro";
import tokens from "../../../../../packages/component-library/src/station-tokens.json?raw";
import palettes from "../../../../../packages/component-library/src/project-palettes.json?raw";
import brief from "../../../../../docs/design/AGENTS.md?raw";

export function getStaticPaths() {
  return [
    { params: { file: "station-tokens.json" }, props: { content: tokens } },
    { params: { file: "project-palettes.json" }, props: { content: palettes } },
    { params: { file: "AGENTS.md" }, props: { content: brief } },
  ];
}

export const GET: APIRoute = ({ props }) => new Response(props.content);
