/**
 * Opens a feature's place (bragd_core::features::Feature::open): a Settings area
 * (`settings:peers`), a page of its own (`page:clubs`), Play online on a server
 * (`online:ogs:go`), or the sidebar item of the first Family shown that has it (`item:engines`).
 * @param {any} snap @param {string} open @param {(page: any) => void} go
 */
export function openPlace(snap, open, go) {
  const [kind, what, family] = open.split(":");
  if (kind === "online") return go({ kind: "online", server: what, family });
  if (kind === "settings") return go({ kind: "settings", area: what });
  if (kind === "page") return go({ kind: what });
  const sb = snap.sidebar;
  const families = sb.kind === "families" ? sb.families : sb.kind === "one" ? [sb.family] : [];
  const f = families.find((/** @type {any} */ f) => f.items.includes(what));
  go(f ? { kind: "item", family: f.id, item: what } : { kind: "settings" });
}
