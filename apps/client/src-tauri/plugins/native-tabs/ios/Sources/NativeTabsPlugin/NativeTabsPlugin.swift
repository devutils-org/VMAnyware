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

/// Covers the web view, but only the tab bar takes touches.
final class PassthroughView: UIView {
  weak var tabBar: UITabBar?

  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard let hit = super.hitTest(point, with: event), let tabBar = tabBar,
      hit.isDescendant(of: tabBar)
    else { return nil }
    return hit
  }
}

/// An empty, transparent tab page. The web content shows through it.
final class TabPage: UIViewController {
  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .clear
  }
}

class NativeTabsPlugin: Plugin, UITabBarControllerDelegate {
  private var host: PassthroughView?
  private var controller: UITabBarController?
  private var tabs: [TabArgs] = []

  @objc public func setTabs(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetTabsArgs.self)
    DispatchQueue.main.async {
      guard let controller = self.attach() else {
        invoke.reject("No view to attach the tab bar to")
        return
      }
      if args.tabs.map(\.id) != self.tabs.map(\.id) {
        controller.viewControllers = args.tabs.map { _ in TabPage() }
      }
      for (page, tab) in zip(controller.viewControllers ?? [], args.tabs) {
        let item = page.tabBarItem ?? UITabBarItem()
        item.title = tab.title
        item.image = UIImage(systemName: tab.symbol)
        item.badgeValue = tab.badge
        page.tabBarItem = item
      }
      self.tabs = args.tabs
      if let index = args.tabs.firstIndex(where: { $0.id == args.selected }),
        controller.selectedIndex != index
      {
        controller.selectedIndex = index
      }
      self.host?.isHidden = args.hidden
      invoke.resolve()
    }
  }

  /// Scrolling down shrinks the bar toward its bottom edge; scrolling up restores it.
  @objc public func setCompact(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SetCompactArgs.self)
    DispatchQueue.main.async {
      guard let bar = self.controller?.tabBar else {
        invoke.resolve()
        return
      }
      let scale: CGFloat = 0.8
      let target: CGAffineTransform = args.compact
        ? CGAffineTransform(translationX: 0, y: bar.bounds.height * (1 - scale) / 2).scaledBy(x: scale, y: scale)
        : .identity
      UIView.animate(
        withDuration: 0.45, delay: 0, usingSpringWithDamping: 0.82, initialSpringVelocity: 0,
        options: [.allowUserInteraction, .beginFromCurrentState]
      ) {
        bar.transform = target
      }
      invoke.resolve()
    }
  }

  private func attach() -> UITabBarController? {
    if let controller = controller { return controller }
    guard let root = manager.viewController else { return nil }
    let host = PassthroughView(frame: root.view.bounds)
    host.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    host.backgroundColor = .clear
    let controller = UITabBarController()
    controller.delegate = self
    controller.view.backgroundColor = .clear
    controller.view.frame = host.bounds
    controller.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    controller.overrideUserInterfaceStyle = .dark
    controller.tabBar.tintColor = UIColor(red: 0.663, green: 0.671, blue: 1, alpha: 1)
    root.addChild(controller)
    host.addSubview(controller.view)
    root.view.addSubview(host)
    controller.didMove(toParent: root)
    host.tabBar = controller.tabBar
    self.host = host
    self.controller = controller
    return controller
  }

  func tabBarController(_ tabBarController: UITabBarController, didSelect viewController: UIViewController) {
    let index = tabBarController.selectedIndex
    guard tabs.indices.contains(index) else { return }
    trigger("select", data: ["id": tabs[index].id])
  }
}

@_cdecl("init_plugin_native_tabs")
func initPlugin() -> Plugin {
  return NativeTabsPlugin()
}
