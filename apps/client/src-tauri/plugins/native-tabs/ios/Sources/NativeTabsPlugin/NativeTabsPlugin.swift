import SwiftRs
import Tauri
import UIKit
import WebKit

struct TabArgs: Decodable, Equatable {
  let id: String
  let title: String
  let symbol: String
  let badge: String?
}

struct SetCompactArgs: Decodable {
  let compact: Bool
}

struct SetTabsArgs: Decodable {
  let tabs: [TabArgs]
  let selected: String
  let hidden: Bool
}

/// The system UITabBar pinned to the bottom of the web view. On iOS 26+ UIKit draws
/// the Liquid Glass bar and its selection lens (drag, stretch, magnify) as in
/// Apple's apps. Taps outside the glass capsule reach the page underneath.
final class SystemTabBarView: UIView {
  static let accent = UIColor(red: 0.663, green: 0.671, blue: 1, alpha: 1)
  static let ink = UIColor(white: 1, alpha: 0.72)

  let bar = UITabBar()

  init() {
    super.init(frame: .zero)
    // The app is always dark: keep light ink on the glass.
    overrideUserInterfaceStyle = .dark
    bar.tintColor = Self.accent
    bar.unselectedItemTintColor = Self.ink
    let appearance = UITabBarAppearance()
    for layout in [appearance.stackedLayoutAppearance, appearance.inlineLayoutAppearance, appearance.compactInlineLayoutAppearance] {
      layout.normal.iconColor = Self.ink
      layout.normal.titleTextAttributes = [.foregroundColor: Self.ink]
      layout.selected.iconColor = Self.accent
      layout.selected.titleTextAttributes = [.foregroundColor: Self.accent]
    }
    bar.standardAppearance = appearance
    bar.translatesAutoresizingMaskIntoConstraints = false
    addSubview(bar)
    NSLayoutConstraint.activate([
      bar.leadingAnchor.constraint(equalTo: leadingAnchor),
      bar.trailingAnchor.constraint(equalTo: trailingAnchor),
      bar.topAnchor.constraint(equalTo: topAnchor),
      bar.bottomAnchor.constraint(equalTo: bottomAnchor),
    ])
  }

  required init?(coder: NSCoder) { nil }

  func install(in host: UIView) {
    translatesAutoresizingMaskIntoConstraints = false
    host.addSubview(self)
    NSLayoutConstraint.activate([
      leadingAnchor.constraint(equalTo: host.leadingAnchor),
      trailingAnchor.constraint(equalTo: host.trailingAnchor),
      bottomAnchor.constraint(equalTo: host.bottomAnchor),
    ])
  }

  override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
    bar.point(inside: convert(point, to: bar), with: event)
  }
}

class NativeTabsPlugin: Plugin, UITabBarDelegate {
  private var view: SystemTabBarView?
  private var tabs: [TabArgs] = []
  private var compact = false

  @objc public func setTabs(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetTabsArgs.self)
    DispatchQueue.main.async {
      guard let view = self.attach() else {
        invoke.reject("No view to attach the tab bar to")
        return
      }
      if args.tabs.map(\.id) != self.tabs.map(\.id) {
        view.bar.setItems(args.tabs.enumerated().map { index, _ in UITabBarItem(title: nil, image: nil, tag: index) }, animated: false)
      }
      for (item, tab) in zip(view.bar.items ?? [], args.tabs) {
        item.title = tab.title
        item.image = UIImage(systemName: tab.symbol)
        item.badgeValue = tab.badge
      }
      self.tabs = args.tabs
      let items = view.bar.items ?? []
      if let index = args.tabs.firstIndex(where: { $0.id == args.selected }), items.indices.contains(index),
        view.bar.selectedItem !== items[index]
      {
        view.bar.selectedItem = items[index]
      }
      view.isHidden = args.hidden
      invoke.resolve()
    }
  }

  /// Scrolling down shrinks the bar toward its bottom edge; scrolling up restores it.
  @objc public func setCompact(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetCompactArgs.self)
    DispatchQueue.main.async {
      guard let view = self.view, args.compact != self.compact else {
        invoke.resolve()
        return
      }
      self.compact = args.compact
      let scale: CGFloat = 0.86
      let target: CGAffineTransform = args.compact
        ? CGAffineTransform(translationX: 0, y: view.bounds.height * (1 - scale) / 2).scaledBy(x: scale, y: scale)
        : .identity
      let duration = UIAccessibility.isReduceMotionEnabled ? 0 : 0.24
      UIView.animate(withDuration: duration, delay: 0, options: [.curveEaseOut, .beginFromCurrentState, .allowUserInteraction]) {
        view.transform = target
      }
      invoke.resolve()
    }
  }

  private func attach() -> SystemTabBarView? {
    if let view = view { return view }
    guard let host = manager.viewController?.view else { return nil }
    let view = SystemTabBarView()
    view.bar.delegate = self
    view.install(in: host)
    self.view = view
    return view
  }

  func tabBar(_ tabBar: UITabBar, didSelect item: UITabBarItem) {
    guard tabs.indices.contains(item.tag) else { return }
    trigger("select", data: ["id": tabs[item.tag].id])
  }
}

// Public so release builds keep the C symbol global: an internal function is made
// local by whole-module optimization and the app then fails to link.
@_cdecl("init_plugin_native_tabs")
public func initPlugin() -> Plugin {
  return NativeTabsPlugin()
}
