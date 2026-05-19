import { render, screen } from "@testing-library/react";
import { TemplatesView } from "./TemplatesView";

test("renders template editor and live preview", () => {
  render(<TemplatesView />);

  expect(screen.getByText("Templates")).toBeTruthy();
  expect(screen.getByText("Field builder")).toBeTruthy();
  expect(screen.getByText("Live preview")).toBeTruthy();
});
