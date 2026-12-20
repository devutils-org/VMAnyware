# ADR 0144 — Native iOS tab bar

Status: accepted, 2026-12-14.

## Context

On iPhone, the direct client's navigation was a CSS "glass" dock drawn in the
WKWebView. CSS cannot reproduce iOS 26 Liquid Glass (refraction, selection morph),
and the owner wanted the system look that native apps such as the sibling BitWise
app get from the system tab bar.

## Decision

Add a small local Tauri plugin, `apps/client/src-tauri/plugins/native-tabs`
(`tauri-plugin-native-tabs`). On iOS, its Swift part pins a bare system `UITabBar`
to the bottom of the web view, as the owner's TrickTrack app does. Over the web view
itself, the Liquid Glass bar and its selection lens sample the page; an earlier
`UITabBarController` with empty transparent pages left the lens over blank layers,
so it did not read as glass (changed on 2026-12-20). Touches outside the glass
capsule reach the page.
The web app stays the only owner of navigation state. One `set_tabs` command sends
the tabs (id, title, SF Symbol, badge), the selected tab and whether the bar is
hidden. A tap is reported as a `select` plugin event. `set_compact` scales the bar to 0.86,
anchored to its bottom edge, while the page scrolls down, and restores it on the way
up, near the top, or on a view change, as Instagram does.

The system minimize-on-scroll (`tabBarMinimizeBehavior`) was tried and dropped. It
follows a UIKit scroll view, but the page scrolls inside WebKit overflow elements. It
did not react to a mirrored proxy scroll view, nor did the owner see it working
when the bar tracked WebKit's own child scroll views. The bar is hidden in the
full-window terminal and above the 760px compact breakpoint.

The plugin registers no native part on other platforms, so `set_tabs` fails there.
In that case the web dock stays in use: desktop, Android, iPad-width layouts and
the WebKit fixtures are unchanged. The web dock is hidden only after `set_tabs` has
succeeded.

The new build dependency `tauri-plugin` is pinned to `~2.7.3` to match the locked
Tauri 2.12 crates. The unpinned crate pulled Tauri 2.13, which did not match
`@tauri-apps/api` 2.12.

## Consequences

The iPhone gets the system Liquid Glass tab bar, with no extra runtime dependency.
The plugin adds one Swift source and a reviewed `native-tabs:default` capability:
`set_tabs` plus listener registration. Web content keeps its own bottom clearance.
