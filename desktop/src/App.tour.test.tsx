// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import App from "./App";

const LABELS = [
  "Shrink File Size",
  "Combine PDFs",
  "Split Pages",
  "Organize Pages",
  "Add Watermark",
  "Edit Text",
  "Sign PDF",
  "Fill Form",
  "True Redact",
  "Crop & Details",
  "Images to PDF",
];

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe("guided tour", () => {
  it("walks through every tool in order and finishes", () => {
    render(<App />);
    expect(screen.getByRole("heading", { name: "Welcome to DrDoc" })).toBeTruthy();

    fireEvent.click(screen.getByText("Take a tour"));

    LABELS.forEach((label, i) => {
      const dialog = screen.getByRole("dialog", { name: "Guided tour" });
      expect(within(dialog).getByText("Tour " + (i + 1) + " of 11")).toBeTruthy();
      expect(within(dialog).getByRole("heading", { name: label })).toBeTruthy();
      fireEvent.click(within(dialog).getByText(i === LABELS.length - 1 ? "Done" : "Next"));
    });

    expect(screen.queryByRole("dialog", { name: "Guided tour" })).toBeNull();
  });

  it("dismissing the welcome screen persists for next launch", () => {
    render(<App />);
    fireEvent.click(screen.getByText("Get started"));
    expect(screen.queryByRole("heading", { name: "Welcome to DrDoc" })).toBeNull();
    expect(localStorage.getItem("drdoc-welcomed")).toBe("1");
  });
});