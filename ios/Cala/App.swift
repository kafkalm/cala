import AVFoundation
import UIKit
import WebKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting connectingSceneSession: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: "Cala", sessionRole: connectingSceneSession.role)
        config.delegateClass = SceneDelegate.self
        return config
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options connectionOptions: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = WorkspaceController()
        window.makeKeyAndVisible()
        self.window = window
    }
}

final class WorkspaceController: UIViewController, WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    private let host = MobileHost()
    private var webView: WKWebView!
    private let page = Bundle.main.url(forResource: "index", withExtension: "html")!

    override func loadView() {
        let config = WKWebViewConfiguration()
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "cala")
        webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = self
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.scrollView.bounces = false
        webView.scrollView.showsVerticalScrollIndicator = false
        webView.scrollView.showsHorizontalScrollIndicator = false
        #if DEBUG
        webView.isInspectable = true
        #endif
        webView.isOpaque = false
        webView.backgroundColor = UIColor(named: "CalaPaper")
        registerForTraitChanges([UITraitAccessibilityContrast.self]) { (self: WorkspaceController, _: UITraitCollection) in
            self.webView.evaluateJavaScript(self.paletteScript)
        }
        if #available(iOS 27.1, *) {
            webView.addInteraction(UIHingeInteraction { [weak self] _, update in
                guard let self else { return }
                self.partiallyOpen = update.hinge?.status == .partiallyOpen
                self.updateFold()
            })
        }
        view = webView
        loadWorkspace()
        NotificationCenter.default.addObserver(self, selector: #selector(resume), name: UIApplication.willEnterForegroundNotification, object: nil)
    }

    // A custom bar may use the strip below the camera and status bar on Duo.
    // Leave the usual safe-area layout in place if the strip is occupied.
    private var appliedBarSide: String?

    private func updateBarSide() {
        guard #available(iOS 27.1, *), !webView.isLoading else { return }
        let side = availableBarSide()
        guard appliedBarSide != side else { return }
        appliedBarSide = side
        webView.evaluateJavaScript(side.isEmpty
            ? "document.documentElement.removeAttribute('data-bar-side')"
            : "document.documentElement.dataset.barSide = '\(side)'")
    }

    @available(iOS 27.1, *)
    private func availableBarSide() -> String {
        let edge = traitCollection.verticalBarEdge
        guard edge != .unspecified else { return "" }
        let left = (edge == .leading) == (view.effectiveUserInterfaceLayoutDirection == .leftToRight)
        let inset = left ? view.safeAreaInsets.left : view.safeAreaInsets.right
        // Reserve room for the 54 pt controls and their margins.
        guard inset >= 74 else { return "" }
        // Four centered buttons, with Cala Bot above.
        let halfTabs: CGFloat = 99 // 4 × 44 pt, three 4 pt gaps, padding and rim.
        let compact = view.bounds.height < 450
        let top = view.bounds.midY - halfTabs - (compact ? 48 : 64)
        let bottom = view.bounds.midY + halfTabs
        let strip = CGRect(x: left ? 0 : view.bounds.width - inset,
                           y: top, width: inset, height: bottom - top)
        guard !view.reservedRegions(kind: .occlusion).contains(where: { $0.frame.intersects(strip) }) else { return "" }
        return left ? "left" : "right"
    }

    // A horizontal division can appear without any change to the window size.
    private var partiallyOpen = false
    private var appliedFold: CGRect?

    private func updateFold() {
        guard #available(iOS 27.1, *), !webView.isLoading else { return }
        let fold = partiallyOpen ? webView.reservedRegions(kind: .division, options: .includeInactive)
            .first { $0.frame.width > $0.frame.height }?.frame : nil
        guard fold != appliedFold else { return }
        appliedFold = fold
        if let fold {
            webView.evaluateJavaScript("""
            document.documentElement.style.setProperty('--fold-start', '\(fold.minY)px');
            document.documentElement.style.setProperty('--fold-end', '\(fold.maxY)px');
            document.documentElement.setAttribute('data-tabletop', '');
            """)
        } else {
            webView.evaluateJavaScript("""
            document.documentElement.removeAttribute('data-tabletop');
            document.documentElement.style.removeProperty('--fold-start');
            document.documentElement.style.removeProperty('--fold-end');
            """)
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        updateBarSide()
        updateFold()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        appliedBarSide = nil
        appliedFold = nil
        updateBarSide()
        updateFold()
    }

    // Resolve both styles so Cala's manual theme can differ from the device.
    private var paletteScript: String {
        let palette: [String: UIColor] = [
            "background": .systemGroupedBackground, "card": .secondarySystemGroupedBackground,
            "surface": .tertiarySystemGroupedBackground, "label": .label,
            "secondary": .secondaryLabel, "tertiary": .tertiaryLabel,
            "separator": .separator, "fill": .tertiarySystemFill, "blue": .systemBlue,
            "orange": .systemOrange, "green": .systemGreen, "red": .systemRed
        ]
        func css(_ color: UIColor, _ style: UIUserInterfaceStyle) -> String {
            let traits = traitCollection.modifyingTraits { $0.userInterfaceStyle = style }
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            color.resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
            return "rgb(\(r * 255) \(g * 255) \(b * 255) / \(a))"
        }
        let declarations = palette.map { name, color in
            "--ios-\(name):light-dark(\(css(color, .light)),\(css(color, .dark)));"
        }.joined()
        return "document.documentElement.style.cssText += '\(declarations)'"
    }

    private func loadWorkspace() {
        let scripts = webView.configuration.userContentController
        scripts.removeAllUserScripts()
        let bootstrap = """
        \(paletteScript);
        window.calaMobile={paired:\(host.paired),scope:"\(host.cacheScope)",call:body=>window.webkit.messageHandlers.cala.postMessage(body)};
        """
        scripts.addUserScript(WKUserScript(source: bootstrap, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        webView.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        loadWorkspace()
    }

    @objc private func resume() { host.reconnect() }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage, replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, message.frameInfo.request.url?.standardizedFileURL == page.standardizedFileURL,
              let body = message.body as? [String: Any] else { replyHandler(nil, "Unavailable"); return }
        Task { @MainActor in
            do {
                // After a network response, JS focus alone moves the caret without reopening the keyboard.
                if body["op"] as? String == "focusInput", let id = body["id"] as? String {
                    _ = try await webView.callAsyncJavaScript("document.getElementById(id)?.focus({preventScroll:true})",
                                                            arguments: ["id": id], in: nil, in: .page)
                    replyHandler(nil, nil)
                } else if body["op"] as? String == "scanPairingCode",
                          let title = body["title"] as? String, let manual = body["manual"] as? String {
                    guard AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) != nil else {
                        replyHandler("unavailable", nil)
                        return
                    }
                    guard await AVCaptureDevice.requestAccess(for: .video) else {
                        replyHandler("denied", nil)
                        return
                    }
                    guard presentedViewController == nil, let scene = view.window?.windowScene,
                          scene.activationState != .background else {
                        replyHandler("", nil)
                        return
                    }
                    let scanner = PairingScanner(title: title, enterCode: manual) { replyHandler($0, nil) }
                    present(scanner, animated: true)
                } else if body["op"] as? String == "openCameraSettings" {
                    await UIApplication.shared.open(URL(string: UIApplication.openSettingsURLString)!)
                    replyHandler(nil, nil)
                } else if body["op"] as? String == "pastePairingLink" {
                    replyHandler(UIPasteboard.general.string ?? "", nil)
                } else {
                    replyHandler(try await host.handle(body), nil)
                }
            } catch { replyHandler(nil, error.localizedDescription) }
        }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url else { decisionHandler(.cancel); return }
        if action.targetFrame?.isMainFrame == false {
            decisionHandler(url.absoluteString == "about:srcdoc" ? .allow : .cancel)
            return
        }
        if url.standardizedFileURL == page.standardizedFileURL { decisionHandler(.allow); return }
        if action.navigationType == .linkActivated, ["https", "http", "mailto"].contains(url.scheme ?? "") {
            UIApplication.shared.open(url)
        }
        decisionHandler(.cancel)
    }
}
