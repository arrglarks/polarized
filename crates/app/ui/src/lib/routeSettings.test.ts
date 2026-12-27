import { expect, it } from "vitest";
import { nextPreference, preferenceText } from "./routeSettings";

it("takes shorter, safer and less secure routes in turn", () => {
  const second = nextPreference("Shorter");
  const third = nextPreference(second);
  expect([second, third, nextPreference(third)]).toEqual(["Safer", "LessSecure", "Shorter"]);
});

it("names them as Settings does", () => {
  expect([preferenceText("Shorter"), preferenceText("Safer"), preferenceText("LessSecure")]).toEqual(
    ["Shorter", "Safer", "Less secure"],
  );
});
