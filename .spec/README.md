# Repository Specifications (.spec)

Use one folder per requirement. The existing SPRR specifications live in [`REQ-001-BaseApp/`](REQ-001-BaseApp/). The next requirement uses `REQ-002-<ShortName>/`.

```text
.spec/REQ-001-BaseApp/
  brd.md
  brief.md
  stories.md
  wireframe.html
  plan-manifest.json
  plan-lock.json
  tickets/
    TCK-001.md
```

`/grill` writes the BRD, brief with architecture decisions, user stories, and interactive wireframe. `/plan` writes the manifest, lockfile, and ticket Markdown. `/build` reads that manifest and keeps verification evidence in the same requirement folder.

Use [`qms/OQs/`](../qms/OQs/) for open-question records and link relevant entries from the requirement brief.
