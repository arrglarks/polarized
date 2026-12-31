import { describe, expect, test } from "vitest";
import { centreButton, centreTarget } from "./follow";

const J123555 = 31000709;
const J105443 = 31000007;

describe("centreTarget", () => {
  const cards = { [String(J123555)]: { x: 0, y: 0 }, "group:-31000005": { x: 200, y: 0 } };

  test("is the followed character's card when it is on the canvas", () => {
    expect(centreTarget({ system: J123555, name: "Arr Glarks" }, cards)).toEqual({
      card: String(J123555),
      name: "Arr Glarks",
    });
  });

  test("is nothing with no character to follow", () => {
    expect(centreTarget(null, cards)).toEqual({ card: null, why: "No character to follow on this map" });
  });

  test("is nothing while the character's system is folded away", () => {
    expect(centreTarget({ system: J105443, name: "Bee" }, cards)).toEqual({
      card: null,
      why: "Bee's system is folded into a group",
    });
  });
});

describe("the centre button", () => {
  const bee = { card: String(J123555), name: "Bee" };
  const nothing = { card: null, why: "No character to follow on this map" };

  test("centres once while the card isn't in the middle", () => {
    expect(centreButton(bee, { autoCentre: false, inMiddle: false })).toEqual({
      click: "centre",
      title: "Centre on Bee",
      pressed: false,
    });
  });

  test("switches auto-centre on once the card is in the middle", () => {
    expect(centreButton(bee, { autoCentre: false, inMiddle: true })).toEqual({
      click: "switch on",
      title: "Keep centred on Bee",
      pressed: false,
    });
  });

  test("switches auto-centre off while it is on, wherever the card is", () => {
    for (const inMiddle of [false, true]) {
      expect(centreButton(bee, { autoCentre: true, inMiddle })).toEqual({
        click: "switch off",
        title: "Stop keeping centred on Bee",
        pressed: true,
      });
    }
  });

  test("still switches it off while it waits with nothing to centre on", () => {
    expect(centreButton(nothing, { autoCentre: true, inMiddle: false })).toEqual({
      click: "switch off",
      title: "Stop auto-centre, which is on and waiting for a character on this map",
      pressed: true,
    });
  });

  test("does nothing, and says why, with nothing to centre on and auto-centre off", () => {
    expect(centreButton(nothing, { autoCentre: false, inMiddle: false })).toEqual({
      click: null,
      title: "No character to follow on this map",
      pressed: false,
    });
  });
});
