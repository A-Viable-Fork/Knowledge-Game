// Role: the one hash Trellising uses, sha256 as lowercase hex, taken from the vendored pure-JS
//   implementation so the command core runs the same in Node and in a phone's web view.
// Contract: sha256(text) returns the hex digest of the text's UTF-8 bytes.
// Invariant: byte-for-byte equal to node:crypto's sha256, so every hash a paper already records holds.
"use strict";
export { sha256Hex as sha256 } from "../../vendor/kernel/schema/sha256.mjs";
