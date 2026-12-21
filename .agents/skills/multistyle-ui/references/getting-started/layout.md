# Card, divider, layout

Card: `article` (+`.flat .elevated .compact .spacious .p-0`). Divider: `hr`, `.divider` with label text, `.vr` vertical rule in a flex row. Layout: `.container`, `.grid` (`style="--cols:3"` or `--min:12rem`), `.row` (`.justify-*`, `.align-*`), `.column`.

Topbar app-shell (no left sidebar): `.ms-shell-topbar` / `.layout-topbar` with `> header > nav` + `> main` + `> footer`. Keep top-level nav links to **5–6 items max**; on narrow screens the nav scrolls horizontally without wrapping or crushing links (`overflow-x: auto; white-space: nowrap`). Put additional links in a dropdown/popover menu.
