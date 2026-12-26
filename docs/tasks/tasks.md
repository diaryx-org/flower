---
title: Tasks
description: Deferred work on flower, one file each — a commitment with a done state
created: 2026-09-04
updated: 2026-10-04
contents:
- '[Writing Tools in the Apple views](writing-tools.md)'
- '[Right-to-left text](right-to-left-text.md)'
- '[The Mac app runs unsandboxed](sandboxed-mac-app.md)'
- '[Enter in an HTML document writes whitespace](enter-in-html-writes-whitespace.md)'
- '[Text glued under a closing `</div>` draws until the next full rebuild](text-glued-under-a-closing-div.md)'
- '[An IME composition undoes a keystroke at a time](ime-composition-undo.md)'
- '[Handoff of an open document between the Mac and iOS apps](handoff.md)'
- '[A force click on a date shows no Calendar card](date-event-popover.md)'
- '[Show a commented-out entry as a disabled row](/docs/tasks/disabled-entries.md)'
- '[Closed tasks](/docs/tasks/closed/closed.md)'
- '[What the Mac app does not do yet](/docs/tasks/what-the-mac-app-does-not-do-yet.md)'
- '[twig ends an unclosed Djot code span a byte early](/docs/tasks/twig-ends-an-unclosed-djot-code-span-a-byte-early.md)'
- '[Try Libero again](/docs/tasks/try-libero-again.md)'
- '[Flower''s Dioxus app on unit](/docs/tasks/leafs-dioxus-app-on-unit.md)'
- '[Ship the Dioxus terminal editor as flower](/docs/tasks/ship-the-dioxus-terminal-editor.md)'
- '[A web demo drawn by the Dioxus editor](/docs/tasks/a-dioxus-web-demo.md)'
- '[What iOS does not do yet](/docs/tasks/what-ios-does-not-do-yet.md)'
- '[What Android does not do yet](/docs/tasks/what-android-does-not-do-yet.md)'
- '[What Linux and Windows do not do yet](/docs/tasks/what-linux-and-windows-do-not-do-yet.md)'
- '[A quote''s bar breaks a line Blitz was told not to wrap](/docs/tasks/a-quotes-bar-breaks-a-line-blitz-was-told-not-to-wrap.md)'
- '[Tests leave their fixtures in the temp directory](/docs/tasks/tests-leave-their-fixtures-in-temp.md)'
- '[The terminal and the browser open one half each](/docs/tasks/the-terminal-and-the-browser-open-one-half-each.md)'
- '[The Mac app''s data windows and frontmatter view have not been run on a Mac](/docs/tasks/the-mac-apps-data-windows-have-not-been-run-on-a-mac.md)'
- '[The next generated changelog lists leaf''s whole history](/docs/tasks/the-next-generated-changelog-lists-leafs-whole-history.md)'
- '[A picture test in the app races the picture it waits for](/docs/tasks/a-picture-test-in-the-app-races-the-picture-it-waits-for.md)'
- '[A spindle''s test job cannot finish from an empty cache](/docs/tasks/the-gates-first-run-from-an-empty-cache-may-not-fit-the-spindles-limit.md)'
part_of: '[flower](/README.md)'
---
# Tasks

Work that has been deferred, not work that is planned. A task lands here when
it is worth doing and will not be done in the commit that noticed it; a fix
that takes ten minutes gets a commit, not a file. Each carries `status`
(`open`, `in-progress`, `done`, `dropped`) in its frontmatter — `org tasks`
reads the key — and closing one is an edit, naming the commit or release
that resolved it, never a deletion. What is done then moves to
[Closed tasks](closed/closed.md) (`org shelve`), which is part of this index —
the index is the spine, and what is open is a view of it (`org tasks`) — and
stays findable by grep.

What this is not: a commitment to consumers, which goes in the changelog's
unreleased region; or a description of what shipped, which goes in the
guides.
