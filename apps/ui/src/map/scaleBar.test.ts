import type { Map as MlMap } from "maplibre-gl";
import { afterEach, expect, it } from "vitest";
import { setShownProjection, toMap } from "./mapCoords";
import { lengthLabel, roundLength, ScaleBar } from "./scaleBar";

afterEach(() => setShownProjection("globe"));

it("rounds down to 1, 2, 3 or 5", () => {
  expect([999, 420, 37, 21, 1.4, 0.25].map(roundLength)).toEqual([500, 300, 30, 20, 1, 0.2]);
  expect([500, 1, 0.2, 0.0001].map(lengthLabel)).toEqual(["500 km", "1 km", "200 m", "<1 m"]);
});

it("shows true ground distance on the planet at the true latitude", () => {
  setShownProjection("equirectangular");
  // 0.1° per px at 60°: half the equator's distance.
  const map = {
    on: () => undefined,
    getContainer: () => ({ clientWidth: 800, clientHeight: 400 }),
    unproject: ([x]: [number, number]) => ({ lng: (x - 400) / 100, lat: toMap([0, 60])[1] }),
  } as unknown as MlMap;
  const bar = new ScaleBar(() => 3000).onAdd(map);
  const kmPerDegree = ((Math.PI * 3000) / 180) * 0.5;
  expect(bar.textContent).toBe("20 km");
  expect(parseFloat(bar.style.width)).toBeCloseTo((100 * 20) / kmPerDegree, 1);
});
