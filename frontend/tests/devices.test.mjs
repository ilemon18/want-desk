import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceLists, discoveryLists } from "../src/devices.ts";

test("refresh clears only nearby results and keeps favorites before recent peers", () => {
  const saved = {
    "10.0.0.1": { recent: 22 },
    "10.0.0.2": { recent: 1, favorite: true },
  };
  const found = { "10.0.0.1": "Mac", "10.0.0.3": "PC" };
  assert.deepEqual(deviceLists(saved, found), {
    nearby: ["10.0.0.1", "10.0.0.3"],
    devices: ["10.0.0.2", "10.0.0.1", "10.0.0.3"],
  });
  assert.deepEqual(deviceLists(saved, {}), {
    nearby: [],
    devices: ["10.0.0.2", "10.0.0.1"],
  });
});

test("discovery searches saved names, advertised names and IP within each tab", () => {
  const saved = {
    "10.0.0.1": { name: "Studio", favorite: true },
    "10.0.0.2": { name: "Laptop" },
  };
  const found = { "10.0.0.1": "Office Mac", "10.0.0.3": "Office PC" };
  const { nearby, devices } = deviceLists(saved, found);
  const search = (q) => discoveryLists(devices, nearby, saved, found, q);
  assert.deepEqual(search(" OFFICE "), [nearby, ["10.0.0.1"], ["10.0.0.1"]]);
  assert.deepEqual(search("studio"), [
    ["10.0.0.1"],
    ["10.0.0.1"],
    ["10.0.0.1"],
  ]);
  assert.deepEqual(search("0.2"), [[], ["10.0.0.2"], []]);
});

import { privateDevices, tailLabels } from "../src/devices.ts";
test("private devices sort online first and match aliases, DNS and IP", () => {
  const peers = {
    "100.64.0.2": { name: "A", dns: "a.example.ts.net", online: false },
    "100.64.0.3": { name: "Office", dns: "pc.example.ts.net", online: true },
  };
  const saved = { "100.64.0.2": { name: "Studio" } };
  assert.deepEqual(privateDevices(peers, saved, ""), [
    "100.64.0.3",
    "100.64.0.2",
  ]);
  for (const key of [" PC.example ", "office", "0.3"]) {
    assert.deepEqual(privateDevices(peers, saved, key), ["100.64.0.3"]);
  }
  assert.deepEqual(privateDevices(peers, saved, "studio"), ["100.64.0.2"]);
  assert.deepEqual(privateDevices({}, saved, ""), []);
  assert.equal(new Set(Object.values(tailLabels)).size, 6);
});
