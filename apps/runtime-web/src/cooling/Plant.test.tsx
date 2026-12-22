// @vitest-environment jsdom
import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { initial } from "./model";
import { Plant } from "./Plant";

it("keeps website navigation on the demo and off the connected plant", () => {
  const props = { state: initial(true, 0), source: "Test", action: null };
  const { rerender } = render(<Plant {...props} demo />);
  const back = { name: "Back to OpenWebHMI" };
  expect(screen.getByRole("link", back).getAttribute("href")).toBe("/");
  rerender(<Plant {...props} />);
  expect(screen.queryByRole("link", back)).toBeNull();
});
