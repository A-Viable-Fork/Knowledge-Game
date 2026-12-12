// Role: the catalogue of claim views for the desk: each entry renders one claim from the same record
//   (ref, id, mark, text, register, url), and the person picks which to use in the claim panel and in
//   the reading view. A view is presentation only; none writes a link or changes a claim.
// Contract: VIEWS is a list of {id, name, about, inline, render(claim, ctx) -> HTML string}; inline
//   views sit inside a sentence, so the reading view uses them and falls back to the sign for others; ctx.mark(state,
//   size) returns the design contract's SVG mark. viewById(id) returns an entry or the first.
// Invariant: PURE. Every view escapes the claim text it shows; adding a view is adding one entry here.
"use strict";

const esc = (s) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const short = (s, n) => { const t = String(s ?? ""); return t.length > n ? `${t.slice(0, n - 1).trimEnd()}…` : t; };

export const VIEWS = [
  {
    id: "sign",
    name: "Sign",
    inline: true,
    about: "the mark alone, as a reader of the article sees it",
    render: (c, ctx) => `<span class="v-sign" title="${esc(`${c.ref} (${c.mark}): ${c.text}`)}">${ctx.mark(c.mark, 14)}</span>`,
  },
  {
    id: "sign-id",
    name: "Sign and id",
    inline: true,
    about: "the mark and the claim id",
    render: (c, ctx) => `<span class="v-sign-id" title="${esc(c.text)}">${ctx.mark(c.mark, 13)}<code>${esc(c.ref)}</code></span>`,
  },
  {
    id: "sign-text",
    name: "Sign and words",
    about: "the mark and the claim's first words",
    render: (c, ctx) => `<span class="v-sign-text" title="${esc(c.ref)}">${ctx.mark(c.mark, 13)}<span>${esc(short(c.text, 64))}</span></span>`,
  },
  {
    id: "card",
    name: "Card",
    about: "the mark, id, register and the claim in full",
    render: (c, ctx) => `<span class="v-card">${ctx.mark(c.mark, 16)}<span><code>${esc(c.ref)}</code> <small>${esc(c.mark)}${c.register ? ` · ${esc(c.register)}` : ""}</small><br>${esc(c.text)}</span></span>`,
  },
];

export const viewById = (id) => VIEWS.find((v) => v.id === id) || VIEWS[0];
