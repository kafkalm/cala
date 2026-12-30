import XCTest

@MainActor
final class WorkspaceTests: XCTestCase {
    private var fixtureOrigin: String {
        let value = ProcessInfo.processInfo.environment["CALA_UI_FIXTURE_ORIGIN"] ?? ""
        return value.isEmpty ? "http://127.0.0.1:5165" : value
    }

    private func fixture(_ path: String, method: String? = nil, body: [String: Any]? = nil, origin: String? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: (origin ?? fixtureOrigin) + path)!)
        request.httpMethod = method ?? (body == nil ? "GET" : "POST")
        request.setValue("Bearer cala-mobile-fixture-only-1234567890", forHTTPHeaderField: "Authorization")
        if let body {
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, response) = try await URLSession.shared.data(for: request)
        XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200, String(decoding: data, as: UTF8.self))
        return try JSONSerialization.jsonObject(with: data) as! [String: Any]
    }

    private func usageTrigger(in app: XCUIApplication) -> XCUIElement {
        app.webViews.descendants(matching: .any)
            .matching(NSPredicate(format: "label BEGINSWITH %@", "用量")).firstMatch
    }

    // XCTest can tap a floating control through a partially visible row.
    private func revealRow(_ row: XCUIElement, in app: XCUIApplication) {
        let web = app.webViews.firstMatch
        let search = app.buttons["前往…"].firstMatch
        let bot = app.webViews.buttons["Cala Bot"].firstMatch
        var limit = web.frame.maxY
        for control in [search, bot] where control.exists {
            let frame = control.frame
            if frame.minY > web.frame.midY && row.frame.maxX > frame.minX && row.frame.minX < frame.maxX {
                limit = min(limit, frame.minY)
            }
        }
        let header = usageTrigger(in: app)
        let top = header.exists ? header.frame.maxY : web.frame.minY
        func distance(_ frame: CGRect) -> CGFloat {
            max(top - frame.minY, frame.maxY - limit)
        }
        var frame = row.frame
        while distance(frame) > 0 {
            let speed: XCUIGestureVelocity = distance(frame) > 2 * web.frame.height ? .default : .slow
            if frame.minY < top { web.swipeDown(velocity: speed) }
            else { web.swipeUp(velocity: speed) }
            let next = row.frame
            if distance(next) >= distance(frame) { break }
            frame = next
        }
        XCTAssertGreaterThanOrEqual(row.frame.minY, top)
        XCTAssertLessThanOrEqual(row.frame.maxY, limit)
        XCTAssertTrue(row.isHittable)
    }

    private func paste(_ text: String, into field: XCUIElement, app: XCUIApplication) throws {
        UIPasteboard.general.setItems([["public.utf8-plain-text": text]],
                                     options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(30)])
        let middle = field.coordinate(withNormalizedOffset: CGVector(dx: 0.58, dy: 0.5))
        middle.press(forDuration: 0.8)
        let paste = app.descendants(matching: .any).matching(NSPredicate(format: "label IN %@", ["粘贴", "Paste"])).firstMatch
        guard paste.waitForExistence(timeout: 4) else { return XCTFail(app.debugDescription) }
        paste.tap()
    }

    // The app restores the last Topic on relaunch. Start navigation tests at the
    // workspace while leaving tests of relaunch and offline restoration untouched.
    private func openWorkspace(_ app: XCUIApplication) async throws {
        app.launch()
        try await pairIfNeeded(app)
        let buttons = app.webViews.buttons
        let navigation = buttons.matching(NSPredicate(format: "label IN %@", ["返回", "返回项目", "前往…"])).firstMatch
        guard navigation.waitForExistence(timeout: 10) else { return XCTFail(app.debugDescription) }
        let back = buttons["返回"].firstMatch
        if back.exists { back.tap() }
        let project = buttons["返回项目"].firstMatch
        if project.exists { project.tap() }
    }

    private func pairIfNeeded(_ app: XCUIApplication) async throws {
        // A fresh simulator can still be launching WebKit. Wait for a real
        // destination so a slow first launch isn't mistaken for an existing pair.
        let entry = app.webViews.descendants(matching: .any)
            .matching(NSPredicate(format: "label IN %@", ["连接电脑", "返回", "返回项目", "前往…"])).firstMatch
        guard entry.waitForExistence(timeout: 15) else { return XCTFail(app.debugDescription) }
        guard entry.label == "连接电脑" else { return }
        entry.tap()
        let field = app.textFields["配对码"].firstMatch
        guard field.waitForExistence(timeout: 5) else { return XCTFail(app.debugDescription) }
        let invite = try await fixture("/v1/pairing/invites", body: [:])
        let code = try XCTUnwrap((invite["qr_payload"] as? [String: Any])?["code"] as? String)
        try paste(fixtureOrigin + "/mobile#code=" + code, into: field, app: app)
        XCTAssertTrue(field.waitForNonExistence(timeout: 8))
    }

    // scripts/readme/capture.cjs creates a fresh simulator for each language.
    func testReadmeBoard() async throws {
        let simulator = ProcessInfo.processInfo.environment["SIMULATOR_DEVICE_NAME"] ?? ""
        guard simulator.hasPrefix("Cala README ") else { throw XCTSkip("Requires the README simulator") }
        let zh = simulator.hasSuffix("zh-CN")
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", zh ? "(zh-Hans)" : "(en)", "-AppleLocale", zh ? "zh_CN" : "en_US"]
        app.launchEnvironment["CALA_PAIR_URL"] = ""
        app.launch()
        func tap(_ label: String) throws {
            let element = app.webViews.descendants(matching: .any)[label].firstMatch
            guard element.waitForExistence(timeout: 10) else { return XCTFail(label) }
            element.tap()
        }
        try tap(zh ? "连接电脑" : "Connect Computer")
        let field = app.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 7))
        let invite = try await fixture("/v1/pairing/invites", body: ["local_url": fixtureOrigin])
        let code = try XCTUnwrap((invite["qr_payload"] as? [String: Any])?["code"] as? String)
        try paste(fixtureOrigin + "/mobile#code=" + code, into: field, app: app)
        XCTAssertTrue(field.waitForNonExistence(timeout: 10))
        for theme in ["light", "dark"] {
            if theme == "dark" {
                try tap(zh ? "设置" : "Settings")
                try tap(zh ? "深色模式" : "Dark Mode")
                try tap(zh ? "返回" : "Back")
            }
            let merge = app.webViews.descendants(matching: .any)
                .matching(NSPredicate(format: "label CONTAINS %@", zh ? "核对退款金额" : "Check cart totals")).firstMatch
            XCTAssertTrue(merge.waitForExistence(timeout: 10))
            try await Task.sleep(nanoseconds: 800_000_000)
            let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            shot.name = "Board-" + theme
            shot.lifetime = .keepAlways
            add(shot)
        }
    }

    // Run in a second xcodebuild invocation after the long-list test populated the
    // previous signed build. The host is disconnected before the updated app launches.
    func testOfflineAfterUpgrade() async throws {
        guard ProcessInfo.processInfo.environment["CALA_CACHE_UPGRADE_TEST"] == "1" else {
            throw XCTSkip("Requires a previous populated app installation")
        }
        _ = try await fixture("/fixture/network/offline", body: [:])
        let app = XCUIApplication()
        app.launch()
        let back = app.buttons["返回项目"].firstMatch
        let board = back.waitForExistence(timeout: 8)
        if board { back.tap() }
        let rows = app.webViews.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Scroll ")).firstMatch
        let loaded = rows.waitForExistence(timeout: 8)
        _ = try await fixture("/fixture/network/online", body: [:])
        XCTAssertTrue(board && loaded, "Updated bundle must retain offline board and project list")
    }

    func testFirstConnectionWithCode() async throws {
        continueAfterFailure = false
        guard let origin = ProcessInfo.processInfo.environment["CALA_UI_FIXTURE_ORIGIN"],
              URL(string: origin)?.host == "127.0.0.1" else {
            throw XCTSkip("Start the isolated Core and local Cala Pair")
        }
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)", "-AppleLocale", "zh_CN"]
        app.launchEnvironment["CALA_PAIR_URL"] = "http://127.0.0.1:8799"
        XCUIDevice.shared.orientation = .portrait
        app.launch()
        func capture(_ name: String) {
            let shot = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
        let connect = app.webViews.descendants(matching: .any)["连接电脑"].firstMatch
        guard connect.waitForExistence(timeout: 10) else { return XCTFail(app.debugDescription) }
        XCTAssertFalse(app.buttons["粘贴配对码"].firstMatch.exists)
        capture("First launch")
        app.buttons["一张看板，多个 Agent"].firstMatch.tap()
        XCTAssertTrue(app.staticTexts["展开卡片，看看每个 Agent 做到了哪一步。"].firstMatch.waitForExistence(timeout: 3))
        capture("Board")
        app.webViews.firstMatch.swipeLeft()
        XCTAssertTrue(app.staticTexts["让雷达留意反馈"].firstMatch.waitForExistence(timeout: 3))
        capture("Radar")
        app.webViews.firstMatch.swipeLeft()
        XCTAssertTrue(app.staticTexts["交给 Cala Bot"].firstMatch.waitForExistence(timeout: 3))
        capture("Cala Bot")
        app.webViews.firstMatch.swipeRight()
        XCTAssertTrue(app.staticTexts["让雷达留意反馈"].firstMatch.waitForExistence(timeout: 3))
        connect.tap()
        let input = app.textFields["配对码"].firstMatch
        guard input.waitForExistence(timeout: 5) else { return XCTFail(app.debugDescription) }
        XCTAssertFalse(app.buttons["关于 Cala Mesh"].firstMatch.exists)
        XCTAssertTrue(app.buttons["粘贴链接"].firstMatch.isHittable)
        let scan = app.buttons["扫码配对"].firstMatch
        XCTAssertTrue(scan.isHittable)
        let keyboard = app.keyboards.firstMatch
        guard keyboard.waitForExistence(timeout: 3) else {
            capture("Missing keyboard")
            return XCTFail(app.debugDescription)
        }
        XCTAssertLessThanOrEqual(input.frame.maxY, keyboard.frame.minY)
        capture("Scan or enter")
        func enterDigits(_ text: String) {
            for digit in text { keyboard.keys[String(digit)].tap() }
        }
        enterDigits("07")
        capture("Enter code")
        #if targetEnvironment(simulator)
        scan.tap()
        XCTAssertTrue(app.staticTexts["相机不可用，请输入配对码"].firstMatch.waitForExistence(timeout: 4))
        XCTAssertEqual(input.value as? String, "07")
        XCTAssertTrue(keyboard.waitForExistence(timeout: 4))
        capture("Camera fallback")
        #endif
        enterDigits("8")
        XCTAssertEqual(input.value as? String, "078")
        input.coordinate(withNormalizedOffset: CGVector(dx: 0.18, dy: 0.5)).tap()
        enterDigits("5")
        XCTAssertEqual(input.value as? String, "058")
        app.buttons["关闭"].firstMatch.tap()
        guard input.waitForNonExistence(timeout: 3) else {
            capture("Close failed")
            return XCTFail(app.debugDescription)
        }
        connect.tap()
        XCTAssertTrue(input.waitForExistence(timeout: 3))
        XCTAssertEqual(input.value as? String, "058")
        // An unreachable computer is retryable. An expired code needs a new value.
        try paste("http://127.0.0.1:0/mobile#code=offline", into: input, app: app)
        let offline = app.staticTexts["无法连接电脑，请检查网络"].firstMatch
        XCTAssertTrue(offline.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["重试"].firstMatch.exists)
        capture("Offline")
        let issued = try await fixture("/v1/pairing/code", body: [:])
        let code = try XCTUnwrap(issued["code"] as? String)
        try paste("0000 – 0000", into: input, app: app)
        XCTAssertTrue(app.staticTexts["配对码已过期或不存在"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(input.value as? String, "00000000")
        capture("Bad code")
        XCTAssertTrue(keyboard.waitForExistence(timeout: 3), app.debugDescription)
        enterDigits(code)
        capture("After last digit")
        XCTAssertTrue(input.waitForNonExistence(timeout: 2))
        XCTAssertTrue(keyboard.waitForNonExistence(timeout: 2))
        let project = app.buttons["项目"].firstMatch
        guard project.waitForExistence(timeout: 10) else { return XCTFail(app.debugDescription) }
        capture("Connected")
        app.terminate()
        app.launch()
        XCTAssertTrue(project.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(input.exists)
        XCTAssertFalse(connect.exists)
        capture("Reopened")
    }

    func testInviteFromPhone() async throws {
        guard !(ProcessInfo.processInfo.environment["CALA_UI_FIXTURE_ORIGIN"] ?? "").isEmpty else {
            throw XCTSkip("Requires an isolated Core configured for local Cala Pair")
        }
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)", "-AppleLocale", "zh_CN"]
        try await openWorkspace(app)
        func tap(_ name: String) throws {
            let button = app.webViews.descendants(matching: .any)[name].firstMatch
            guard button.waitForExistence(timeout: 6) else { XCTFail(app.debugDescription); return }
            button.tap()
        }
        try tap("项目")
        try tap("设置")
        try tap("高级")
        try tap("邀请新设备")
        let copy = app.buttons["复制配对码"].firstMatch
        guard copy.waitForExistence(timeout: 10) else { return XCTFail(app.debugDescription) }
        copy.tap()
        XCTAssertTrue(app.buttons["已复制"].firstMatch.waitForExistence(timeout: 5))
        let state = try await fixture("/v1/pairing/code")
        XCTAssertEqual(state["state"] as? String, "active")
        try tap("取消配对")
        XCTAssertTrue(copy.waitForNonExistence(timeout: 5))
        let cancelled = try await fixture("/v1/pairing/code")
        XCTAssertEqual(cancelled["state"] as? String, "inactive")
    }

    func testUsageAndBotNavigation() async throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)", "-AppleLocale", "zh_CN"]
        try await openWorkspace(app)
        let buttons = app.webViews.buttons
        let usage = usageTrigger(in: app)
        let bot = buttons["Cala Bot"].firstMatch
        func capture(_ name: String) {
            let shot = XCTAttachment(screenshot: app.screenshot())
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
        XCTAssertTrue(usage.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(bot.isHittable)
        capture("Usage entry")
        usage.tap()
        let statistics = buttons["Token 统计"].firstMatch
        XCTAssertTrue(statistics.waitForExistence(timeout: 5))
        let refresh = buttons["刷新额度"].firstMatch
        XCTAssertTrue(refresh.waitForExistence(timeout: 5))
        XCTAssertTrue(refresh.isHittable)
        capture("Usage panel")
        refresh.tap()
        statistics.tap()
        let closeStatistics = buttons["关闭"].firstMatch
        XCTAssertTrue(closeStatistics.waitForExistence(timeout: 5))
        XCTAssertTrue(app.webViews.staticTexts["缓存命中率"].firstMatch.waitForExistence(timeout: 5))
        XCTAssertTrue(app.webViews.staticTexts["预估费用"].firstMatch.exists)
        XCTAssertFalse(buttons["明细"].firstMatch.exists)
        capture("Token statistics")
        let model = app.webViews.descendants(matching: .any)["模型"].firstMatch
        XCTAssertTrue(model.waitForExistence(timeout: 5))
        model.tap()
        capture("Token distribution by model")
        closeStatistics.tap()
        XCTAssertTrue(usage.waitForExistence(timeout: 5))
        bot.tap()
        XCTAssertTrue(app.textViews["发消息给 Cala Bot…"].firstMatch.waitForExistence(timeout: 5))
    }

    func testBotOverviewNavigation() async throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(zh-Hans)", "-AppleLocale", "zh_CN"]
        XCUIDevice.shared.orientation = .portrait
        try await openWorkspace(app)

        let buttons = app.webViews.buttons
        let bot = buttons["Cala Bot"].firstMatch
        XCTAssertTrue(bot.waitForExistence(timeout: 10), app.debugDescription)
        bot.tap()
        let composer = app.textViews["发消息给 Cala Bot…"].firstMatch
        XCTAssertTrue(composer.waitForExistence(timeout: 5), app.debugDescription)
        func capture(_ name: String) {
            let shot = XCTAttachment(screenshot: app.screenshot())
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
        let overview = app.webViews.descendants(matching: .any)["概览"].firstMatch
        XCTAssertTrue(overview.waitForExistence(timeout: 3), app.debugDescription)
        capture("Cala Bot chat")
        composer.tap()
        let tutorial = app.keyboards.buttons["Continue"].firstMatch
        if tutorial.exists { tutorial.tap() }
        composer.typeText("iOS draft")
        XCTAssertEqual(composer.value as? String, "iOS draft")
        if app.keyboards.firstMatch.exists {
            XCTAssertLessThanOrEqual(composer.frame.maxY, app.keyboards.firstMatch.frame.minY)
        }
        capture("Cala Bot keyboard")
        overview.tap()
        let files = buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "交付物")).firstMatch
        XCTAssertTrue(files.waitForExistence(timeout: 5), app.debugDescription)
        let back = buttons.matching(identifier: "返回")
        let close = buttons["关闭"].firstMatch
        XCTAssertTrue(close.exists, app.debugDescription)
        XCTAssertEqual(back.count, 0)
        capture("Cala Bot overview")
        files.tap()
        XCTAssertTrue(files.waitForNonExistence(timeout: 3))
        XCTAssertEqual(back.count, 1)
        capture("Cala Bot files")
        back.firstMatch.tap()
        XCTAssertTrue(files.waitForExistence(timeout: 3))
        for group in ["动态", "定时任务"] {
            let section = buttons.matching(NSPredicate(format: "label BEGINSWITH %@", group)).firstMatch
            XCTAssertTrue(section.isHittable)
            section.tap()
            XCTAssertTrue(files.waitForNonExistence(timeout: 3))
            XCTAssertEqual(back.count, 1)
            capture("Cala Bot " + group)
            back.firstMatch.tap()
            XCTAssertTrue(files.waitForExistence(timeout: 3))
        }
        close.tap()
        XCTAssertTrue(files.waitForNonExistence(timeout: 3))
        XCTAssertTrue(composer.waitForExistence(timeout: 3))
        XCTAssertEqual(composer.value as? String, "iOS draft")
        composer.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5)).tap()
        composer.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 9))
        XCTAssertEqual(composer.value as? String, composer.placeholderValue)
        overview.tap()
        XCTAssertTrue(files.waitForExistence(timeout: 3), app.debugDescription)
        let handle = close.coordinate(withNormalizedOffset: CGVector(dx: -3, dy: 0))
        handle.press(forDuration: 0.12, thenDragTo: handle.withOffset(CGVector(dx: 0, dy: 460)))
        XCTAssertTrue(files.waitForNonExistence(timeout: 3), app.debugDescription)
        XCTAssertEqual(back.count, 1)
        let settings = app.webViews.descendants(matching: .any)["设置"].firstMatch
        settings.tap()
        XCTAssertTrue(close.waitForExistence(timeout: 3))
        capture("Cala Bot settings")
        close.tap()
        XCTAssertTrue(close.waitForNonExistence(timeout: 3))
        back.firstMatch.tap()
        XCTAssertTrue(bot.waitForExistence(timeout: 3))
    }

    func testMobileProjectNavigation() async throws {
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        try await openWorkspace(app)
        func capture(_ name: String) {
            let image = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            image.name = name
            image.lifetime = .keepAlways
            add(image)
        }
        func selectTab(_ name: String) {
            let drawer = app.buttons["工作区导航"].firstMatch
            if drawer.exists { drawer.tap() }
            let tab = app.buttons[name].firstMatch
            XCTAssertTrue(tab.waitForExistence(timeout: 8), app.debugDescription)
            XCTAssertGreaterThanOrEqual(tab.frame.width, 44)
            XCTAssertGreaterThanOrEqual(tab.frame.height, 44)
            tab.tap()
        }
        let search = app.buttons["前往…"].firstMatch
        guard search.waitForExistence(timeout: 15) else { return XCTFail(app.debugDescription) }
        selectTab("需要你")
        XCTAssertTrue(search.isHittable)
        capture("Inbox")
        selectTab("项目")
        let row = app.webViews.buttons["Cala Test"].firstMatch
        guard row.waitForExistence(timeout: 8) else { return XCTFail(app.debugDescription) }
        if !app.buttons["工作区导航"].firstMatch.exists {
            let projects = app.buttons["项目"].firstMatch
            XCTAssertTrue(projects.isHittable)
            XCTAssertFalse(search.frame.intersects(projects.frame))
        }
        revealRow(row, in: app)
        capture("Projects")
        let usage = usageTrigger(in: app)
        let settings = app.webViews.buttons["设置"].firstMatch
        XCTAssertTrue(settings.isHittable)
        XCTAssertEqual(settings.frame.midY, usage.frame.midY, accuracy: 1)
        XCTAssertTrue((0...12).contains(settings.frame.minX - usage.frame.maxX))
        settings.tap()
        let back = app.webViews.buttons["返回"].firstMatch
        XCTAssertTrue(back.waitForExistence(timeout: 5))
        back.tap()
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        row.tap()
        let picker = app.webViews.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", "切换项目 ")).firstMatch
        guard picker.waitForExistence(timeout: 8) else { return XCTFail(app.debugDescription) }
        capture("Board")
        let web = app.webViews.firstMatch
        if web.frame.width < 640 {
            let needsYou = web.switches.matching(NSPredicate(format: "label MATCHES %@", "需要你 [0-9]+")).firstMatch
            let working = web.switches.matching(NSPredicate(format: "label MATCHES %@", "工作中 [0-9]+")).firstMatch
            XCTAssertTrue(needsYou.waitForExistence(timeout: 4), app.debugDescription)
            needsYou.tap()
            let start = web.coordinate(withNormalizedOffset: CGVector(dx: 0.72, dy: 0.54))
            let end = web.coordinate(withNormalizedOffset: CGVector(dx: 0.15, dy: 0.54))
            start.press(forDuration: 0.05, thenDragTo: end)
            let selected = NSPredicate(format: "value == %@", "1")
            await fulfillment(of: [expectation(for: selected, evaluatedWith: working)], timeout: 4)
            capture("Working")
            if ProcessInfo.processInfo.environment["CALA_ROTATION_CHECK"] == "1" {
                // Device Hub controls Duo's display. Require a real geometry change.
                for landscape in [true, false, true, false] {
                    print(landscape ? "CALA_WAIT_LANDSCAPE" : "CALA_WAIT_PORTRAIT")
                    let rotated = NSPredicate { _, _ in (web.frame.width > web.frame.height) == landscape }
                    await fulfillment(of: [expectation(for: rotated, evaluatedWith: web)], timeout: 45)
                    XCTAssertTrue(picker.isHittable)
                    XCTAssertTrue(selected.evaluate(with: working))
                    capture(landscape ? "Board landscape" : "Board portrait")
                }
            }
            needsYou.tap()
            await fulfillment(of: [expectation(for: selected, evaluatedWith: needsYou)], timeout: 4)
        }
        picker.tap()
        let item = app.webViews.descendants(matching: .any).matching(NSPredicate(format: "label == %@", "灵感")).firstMatch
        guard item.waitForExistence(timeout: 5) else { return XCTFail(app.debugDescription) }
        capture("Switch")
        item.tap()
        let switched = app.webViews.descendants(matching: .any).matching(NSPredicate(format: "label == %@", "切换项目 灵感")).firstMatch
        XCTAssertTrue(switched.waitForExistence(timeout: 5))
        XCTAssertTrue(switched.isHittable)
        XCTAssertTrue(app.buttons["返回项目"].firstMatch.waitForExistence(timeout: 4))
        app.buttons["返回项目"].firstMatch.tap()
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        selectTab("看板")
        XCTAssertTrue(web.descendants(matching: .any)["看板菜单"].firstMatch.waitForExistence(timeout: 5))
        XCTAssertTrue(search.isHittable)
        XCTAssertTrue(web.buttons["Cala Test"].firstMatch.waitForExistence(timeout: 5))
        capture("Kanban")
    }

    func testFloatingGoToWithKeyboard() async throws {
        let app = XCUIApplication()
        try await openWorkspace(app)
        let trigger = app.buttons["前往…"]
        XCTAssertTrue(trigger.waitForExistence(timeout: 8), app.debugDescription)
        trigger.tap()
        let field = app.webViews.descendants(matching: .any).matching(NSPredicate(format: "elementType == %d OR elementType == %d", XCUIElement.ElementType.comboBox.rawValue, XCUIElement.ElementType.textField.rawValue)).firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 6), app.debugDescription)
        field.tap()
        field.typeText("Cache")
        let create = app.buttons.matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS %@", "Topic", "Cache")).firstMatch
        XCTAssertTrue(create.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.exists)
        XCTAssertTrue(create.isHittable)
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "Duo Go To with keyboard"
        screenshot.lifetime = .keepAlways
        add(screenshot)
        XCTAssertLessThanOrEqual(field.frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        app.buttons["清空"].firstMatch.tap()
        XCTAssertTrue(app.keyboards.firstMatch.exists)
        field.typeText("Cache")
        XCTAssertTrue(create.waitForExistence(timeout: 5))
        create.tap()
        let description = app.textViews["你想做什么？"].firstMatch
        guard description.waitForExistence(timeout: 5) else { return XCTFail(app.debugDescription) }
        XCTAssertEqual(description.value as? String, "Cache")
    }

    func testOfflineSessionRelaunch() async throws {
        guard ProcessInfo.processInfo.environment["CALA_CACHE_NETWORK_TEST"] == "1" else {
            throw XCTSkip("Requires the switchable localhost cache fixture")
        }
        continueAfterFailure = false
        _ = try await fixture("/fixture/network/online", body: [:])
        let title = "Cache " + UUID().uuidString.prefix(6)
        let project = try await fixture("/v1/projects", body: ["name": "Cala Test Cache", "space_id": "personal"])
        let started = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let app = XCUIApplication()
        try await openWorkspace(app)
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        let nav = app.buttons["工作区导航"].firstMatch
        if nav.exists { nav.tap() }
        let attention = app.buttons["需要你"].firstMatch
        if attention.exists { attention.tap() }
        XCTAssertTrue(row.waitForExistence(timeout: 20),app.debugDescription)
        row.tap()
        let allow = app.buttons["允许一次"]
        XCTAssertTrue(allow.waitForExistence(timeout: 15), app.debugDescription)
        let composer = app.textViews["输入消息…"]
        composer.tap()
        composer.typeText("offline cache draft")
        XCUIDevice.shared.press(.home)
        app.activate()
        XCTAssertEqual(composer.value as? String, "offline cache draft")
        composer.typeText(" retained")
        XCTAssertEqual(composer.value as? String, "offline cache draft retained")
        _ = try await fixture("/fixture/network/offline", body: [:])
        app.terminate()
        app.launch()
        XCTAssertTrue(composer.waitForExistence(timeout: 8),app.debugDescription)
        XCTAssertEqual(composer.value as? String, "offline cache draft retained")
        XCTAssertTrue(app.staticTexts["approve"].firstMatch.exists,app.debugDescription)
        XCTAssertFalse(allow.exists && allow.isEnabled)
        _ = try await fixture("/fixture/network/online", body: [:])
        XCTAssertTrue(allow.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertEqual(composer.value as? String, "offline cache draft retained")
        let taskID = try XCTUnwrap((started["task"] as? [String: Any])?["id"] as? String)
        let requests = try await fixture("/v1/tasks/\(taskID)/requests")
        let pending = try XCTUnwrap((requests["requests"] as? [[String: Any]])?.first)
        let requestID = try XCTUnwrap(pending["id"] as? String)
        let interaction = try XCTUnwrap(pending["interaction"] as? [String: Any])
        let action = try XCTUnwrap((interaction["actions"] as? [[String: Any]])?.first?["id"] as? String)
        _ = try await fixture("/fixture/network/offline", body: [:])
        _ = try await fixture("/v1/tasks/\(taskID)/requests/\(requestID)/respond",
            body: ["response": ["kind": "approval", "action_id": action]], origin: "http://127.0.0.1:5168")
        _ = try await fixture("/fixture/network/online", body: [:])
        XCTAssertTrue(app.staticTexts["Answered approve"].firstMatch.waitForExistence(timeout: 15))
        XCTAssertFalse(allow.exists)
        XCTAssertEqual(composer.value as? String, "offline cache draft retained")
    }

    func testRestoreFromSecondArchivePage() async throws {
        continueAfterFailure = false
        let name = "Cala Test Archive " + UUID().uuidString.prefix(6)
        let project = try await fixture("/v1/projects", body: ["name": name, "space_id": "personal"])
        let projectID = try XCTUnwrap(project["id"] as? String)
        let oldest = "First archived topic"
        for index in 1...56 {
            let title = index == 1 ? oldest : "Review \(index)" + (index % 4 == 0 ? " · 检查项目状态和上次同步之后的更改" : "")
            let topic = try await fixture("/v1/topics", body: ["project_id": projectID, "title": title, "worktree": false])
            let id = try XCTUnwrap(topic["id"] as? String)
            _ = try await fixture("/v1/topics/\(id)/archive", method: "POST")
        }
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        try await openWorkspace(app)
        let web = app.webViews.firstMatch
        let projects = app.buttons["项目"].firstMatch
        XCTAssertTrue(projects.waitForExistence(timeout: 10))
        projects.tap()
        let row = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", name)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 8))
        revealRow(row, in: app)
        row.tap()
        let menu = web.descendants(matching: .any)["看板菜单"].firstMatch
        XCTAssertTrue(menu.waitForExistence(timeout: 8), web.debugDescription)
        menu.tap()
        let archive = web.descendants(matching: .any)["已归档"].firstMatch
        XCTAssertTrue(archive.waitForExistence(timeout: 5), web.debugDescription)
        archive.tap()
        let newest = web.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "恢复 Review 56")).firstMatch
        XCTAssertTrue(newest.waitForExistence(timeout: 5), web.debugDescription)
        let restore = web.buttons["恢复 " + oldest].firstMatch
        for _ in 0..<12 {
            if restore.exists && restore.isHittable { break }
            web.swipeUp(velocity: .fast)
        }
        XCTAssertTrue(restore.exists && restore.isHittable, web.debugDescription)
        restore.tap()
        XCTAssertTrue(restore.waitForNonExistence(timeout: 5))
        XCTAssertTrue(web.buttons["恢复 Review 2"].firstMatch.isHittable)
        let page = try await fixture("/v1/spaces/personal/archive?project_id=\(projectID)&q=First")
        let remaining = try XCTUnwrap(page["items"] as? [[String: Any]])
        XCTAssertTrue(remaining.isEmpty)
    }

    func testLongProjectListRetainsPositionOnReturn() async throws {
        continueAfterFailure = false
        let prefix = "Cala Test Scroll " + UUID().uuidString.prefix(6) + " "
        for index in 1...48 {
            _ = try await fixture("/v1/projects", body: [
                "name": prefix + String(format: "%02d", index),
                "space_id": "personal"
            ])
        }
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        try await openWorkspace(app)
        let projects = app.buttons["项目"].firstMatch
        XCTAssertTrue(projects.waitForExistence(timeout: 15))
        projects.tap()
        let web = app.webViews.firstMatch
        let rows = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Scroll "))
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 15))
        func visibleRows(_ candidates: XCUIElementQuery) -> [XCUIElement] {
            let region = web.frame.insetBy(dx: 0, dy: 85)
            return candidates.allElementsBoundByIndex.filter { region.contains($0.frame) && $0.isHittable }
        }
        let initial = Set(visibleRows(web.buttons).map(\.label))
        XCTAssertFalse(initial.isEmpty)
        for _ in 0..<3 { web.swipeUp(velocity: .slow) }
        let middle = visibleRows(rows)
        let anchor = try XCTUnwrap(middle.first { !initial.contains($0.label) })
        let label = anchor.label
        let y = anchor.frame.minY
        anchor.tap()
        let picker = web.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", "切换项目 ")).firstMatch
        guard picker.waitForExistence(timeout: 8) else { return XCTFail(app.debugDescription) }
        let current = String(picker.label.dropFirst("切换项目 ".count))
        picker.tap()
        let matches = web.descendants(matching: .any).matching(NSPredicate(format: "label == %@", current))
        XCTAssertTrue(matches.firstMatch.waitForExistence(timeout: 5))
        let image = XCTAttachment(screenshot: app.screenshot())
        image.name = "Selected project"
        image.lifetime = .keepAlways
        add(image)
        let option = try XCTUnwrap(matches.allElementsBoundByIndex.first { $0.isHittable }, web.debugDescription)
        option.tap()
        let back = app.buttons["返回项目"]
        XCTAssertTrue(back.waitForExistence(timeout: 10))
        back.tap()
        let restored = web.buttons[label].firstMatch
        XCTAssertTrue(restored.waitForExistence(timeout: 10))
        let after = restored.frame.minY
        XCTAssertTrue(restored.isHittable)
        XCTAssertEqual(after, y, accuracy: 2, "List position changed on return")
        if ProcessInfo.processInfo.environment["CALA_CACHE_NETWORK_TEST"] == "1" {
            _ = try await fixture("/fixture/network/offline", body: [:])
            app.terminate()
            app.launch()
            XCTAssertTrue(restored.waitForExistence(timeout: 8),app.debugDescription)
            XCTAssertTrue(restored.isHittable)
            XCTAssertEqual(restored.frame.minY, y, accuracy: 2)
            restored.tap()
            XCTAssertTrue(app.buttons["返回项目"].waitForExistence(timeout: 8))
            _ = try await fixture("/fixture/network/online", body: [:])
        }
        print("CALA_SCROLL_RETURN label=\(label) before=\(y) after=\(after)")
    }

    func testJumpToLatest() async throws {
        continueAfterFailure = false
        let title = "Cala Test Session " + UUID().uuidString.prefix(6)
        let project = try await fixture("/v1/projects", body: ["name": title, "space_id": "personal"])
        let started = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let task = try XCTUnwrap((started["task"] as? [String: Any])?["id"] as? String)
        let app = XCUIApplication()
        try await openWorkspace(app)
        let attention = app.buttons["需要你"].firstMatch
        if attention.waitForExistence(timeout: 5) { attention.tap() }
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        revealRow(row, in: app)
        row.tap()
        let allow = app.buttons["允许一次"].firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 10))
        allow.tap()
        XCTAssertTrue(app.staticTexts["Answered approve"].firstMatch.waitForExistence(timeout: 10))
        for _ in 0..<5 {
            _ = try await fixture("/v1/tasks/\(task)/reply", body: ["prompt": "设置页的模型连接怎么分组？先给我看设计稿。"])
            try await Task.sleep(for: .seconds(1))
        }
        let web = app.webViews.firstMatch
        web.swipeDown()
        let latest = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "回到最新")).firstMatch
        XCTAssertTrue(latest.waitForExistence(timeout: 6))
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "Latest"
        shot.lifetime = .keepAlways
        add(shot)
        latest.tap()
        XCTAssertTrue(latest.waitForNonExistence(timeout: 4))
    }

    func testInteractiveSessionReply() async throws {
        continueAfterFailure = false
        let title = "Cala Test Session " + UUID().uuidString.prefix(6)
        let project = try await fixture("/v1/projects", body: ["name": title, "space_id": "personal"])
        let started = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let task = try XCTUnwrap((started["task"] as? [String: Any])?["id"] as? String)
        let app = XCUIApplication()
        try await openWorkspace(app)
        let attention = app.buttons["需要你"].firstMatch
        if attention.waitForExistence(timeout: 5) { attention.tap() }
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        revealRow(row, in: app)
        row.tap()
        let allow = app.buttons["允许一次"].firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 10))
        allow.tap()
        XCTAssertTrue(app.staticTexts["Answered approve"].firstMatch.waitForExistence(timeout: 10))
        _ = try await fixture("/v1/tasks/\(task)/reply", body: ["prompt": "切换网络，看看任务怎么发送"])
        let direct = app.switches["手机直连"].firstMatch
        XCTAssertTrue(direct.waitForExistence(timeout: 15), app.debugDescription)
        // XCTest cannot compute a hit point for switches inside a WKWebView subframe.
        let origin = app.coordinate(withNormalizedOffset: .zero)
        origin.withOffset(CGVector(dx: direct.frame.minX + 18, dy: direct.frame.midY)).tap()
        let result = app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", "iPhone 直发")).firstMatch
        XCTAssertTrue(result.waitForExistence(timeout: 5), app.debugDescription)
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "Session visualization"
        shot.lifetime = .keepAlways
        add(shot)
    }

    func testRaceDiscussion() async throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        try await openWorkspace(app)
        app.buttons["项目"].firstMatch.tap()
        let web = app.webViews.firstMatch
        let project = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "灵感")).firstMatch
        XCTAssertTrue(project.waitForExistence(timeout: 8), app.debugDescription)
        project.tap()
        app.buttons["新建话题"].firstMatch.tap()
        let intent = web.textViews["你想做什么？"].firstMatch
        XCTAssertTrue(intent.waitForExistence(timeout: 10))
        if (intent.value as? String)?.contains("Export CSV") != true {
            intent.tap()
            intent.typeText("Export CSV")
        }
        web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "执行方式")).firstMatch.tap()
        let race = web.switches["竞赛"].firstMatch
        // WebKit may include the SVG bounds above the switch in its accessibility frame.
        let toggle = race.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 1))
            .withOffset(CGVector(dx: -20, dy: -12))
        if race.value as? String == "1" {
            toggle.tap()
            XCTAssertTrue(web.buttons["添加 C"].firstMatch.waitForNonExistence(timeout: 3))
        }
        toggle.tap()
        let discuss = web.buttons["先讨论验收"].firstMatch
        XCTAssertTrue(discuss.waitForExistence(timeout: 8), app.debugDescription)
        discuss.tap()
        let question = web.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "列表有分页")).firstMatch
        XCTAssertTrue(question.waitForExistence(timeout: 12), app.debugDescription)
        let input = web.textViews["输入消息…"].firstMatch
        func reply(_ text: String) {
            input.tap()
            input.typeText(text)
            web.buttons["发送"].firstMatch.tap()
        }
        func sheet(_ count: Int) -> XCUIElement {
            web.buttons.matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS %@", "验收标准", String(count))).firstMatch
        }
        XCTAssertFalse(sheet(2).exists)
        reply("All pages")
        XCTAssertTrue(sheet(2).waitForExistence(timeout: 8), app.debugDescription)
        reply("Excel")
        XCTAssertTrue(sheet(3).waitForExistence(timeout: 8), app.debugDescription)
        func shot(_ name: String) {
            let screen = XCTAttachment(screenshot: app.screenshot())
            screen.name = name
            screen.lifetime = .keepAlways
            add(screen)
        }
        shot("discussion")
        sheet(3).tap()
        let start = web.buttons["确认并开赛"].firstMatch
        XCTAssertTrue(start.waitForExistence(timeout: 5), app.debugDescription)
        shot("standards")
        start.tap()
        XCTAssertTrue(start.waitForNonExistence(timeout: 12), app.debugDescription)
    }

    func testProjectHistoryAndChecks() async throws {
        continueAfterFailure = false
        let title = "检查导出 " + UUID().uuidString.prefix(6)
        let entries = (0..<20).map { i in
            ["agent": ["agent": "codex", "model": i % 2 == 0 ? "fixture-lead" : "fixture-worker"]]
        }
        let reviewer = ["agent": "codex", "model": "fixture-lead"]
        let proposal = try await fixture("/v1/race-criteria", body: [
            "project_id": "inspiration", "prompt": "fixture-acceptance", "agent": reviewer,
            "branches": [], "request_id": UUID().uuidString
        ])
        let started = try await fixture("/v1/topics/start", body: [
            "project_id": "inspiration", "title": title, "prompt": "fixture-acceptance",
            "race": ["kind": "individual", "contestants": entries,
                     "acceptance": ["agent": reviewer, "base": try XCTUnwrap(proposal["base"] as? String), "criteria": [["title":"筛选范围","description":"核对导出范围"]]]]
        ])
        let app = XCUIApplication()
        try await openWorkspace(app)
        app.buttons["项目"].firstMatch.tap()
        let web = app.webViews.firstMatch
        let project = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "灵感")).firstMatch
        XCTAssertTrue(project.waitForExistence(timeout: 8))
        project.tap()
        let lane = web.switches.matching(NSPredicate(format: "label MATCHES %@", "需要你 [0-9]+")).firstMatch
        XCTAssertTrue(lane.waitForExistence(timeout: 6))
        lane.tap()
        let summary = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "通过 10/20")).firstMatch
        XCTAssertTrue(summary.waitForExistence(timeout: 35), app.debugDescription)
        app.buttons["新建话题"].firstMatch.tap()
        let history = app.buttons["已有会话"].firstMatch
        XCTAssertTrue(history.waitForExistence(timeout: 8), app.debugDescription)
        history.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
        let row = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "Existing sessions"
        shot.lifetime = .keepAlways
        add(shot)
        // WebKit on iOS 18 can include SVG path bounds in the accessibility
        // rectangle. The bottom edge remains aligned with the list row.
        row.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 1)).withOffset(CGVector(dx: 0, dy: -30)).tap()
        let check = web.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "验收 ")).firstMatch
        XCTAssertTrue(check.waitForExistence(timeout: 8), app.debugDescription)
        check.tap()
        let test = web.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", "核对导出范围")).firstMatch
        XCTAssertTrue(test.waitForExistence(timeout: 8), app.debugDescription)
        let race = try XCTUnwrap(started["race"] as? String)
        _ = try await fixture("/v1/races/" + race + "/adopt", body: ["task_id": "original"])
    }

    func testRaceComparison() async throws {
        continueAfterFailure = false
        let prompt = "设置页的模型连接怎么分组？先给我看设计稿。"
        let contestants = [
            ["agent": ["agent": "codex", "model": "fixture-lead"]],
            ["agent": ["agent": "codex", "model": "fixture-worker"]],
            ["agent": ["agent": "codex"]]
        ]
        _ = try await fixture("/v1/topics/start", body: [
            "project_id": "inspiration", "title": "设置页改版", "prompt": prompt,
            "race": ["kind": "individual", "contestants": contestants]
        ])
        let app = XCUIApplication()
        try await openWorkspace(app)
        app.buttons["项目"].firstMatch.tap()
        let web = app.webViews.firstMatch
        let project = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "灵感")).firstMatch
        XCTAssertTrue(project.waitForExistence(timeout: 8), app.debugDescription)
        project.tap()
        let lane = web.switches.matching(NSPredicate(format: "label MATCHES %@", "需要你 [0-9]+")).firstMatch
        XCTAssertTrue(lane.waitForExistence(timeout: 6), app.debugDescription)
        lane.tap()
        let first = web.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "A · " + prompt)).firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        revealRow(first, in: app)
        first.tap()
        XCTAssertTrue(web.buttons["采用 A 并继续"].firstMatch.waitForExistence(timeout: 6), app.debugDescription)
        let from = web.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.46))
        let to = web.coordinate(withNormalizedOffset: CGVector(dx: 0.18, dy: 0.46))
        from.press(forDuration: 0.05, thenDragTo: to)
        let adopt = web.buttons["采用 B 并继续"].firstMatch
        XCTAssertTrue(adopt.waitForExistence(timeout: 5), app.debugDescription)
        web.buttons["对比"].firstMatch.tap()
        XCTAssertTrue(web.buttons["采用 A 并继续"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(adopt.isHittable)
        let image = XCTAttachment(screenshot: app.screenshot())
        image.name = "Compare results"
        image.lifetime = .keepAlways
        add(image)
        let inputs = web.textViews.matching(identifier: "输入消息…")
        XCTAssertEqual(inputs.count, 2)
        inputs.element(boundBy: 1).tap()
        app.typeText("Draft for B")
        let draft = web.textViews.matching(NSPredicate(format: "value == %@", "Draft for B")).firstMatch
        XCTAssertTrue(draft.waitForExistence(timeout: 5), app.debugDescription)
        if app.keyboards.firstMatch.exists {
            XCTAssertLessThanOrEqual(draft.frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        }
        XCTAssertTrue(adopt.isHittable)
        let keyboard = XCTAttachment(screenshot: app.screenshot())
        keyboard.name = "Compose in B"
        keyboard.lifetime = .keepAlways
        add(keyboard)
        adopt.tap()
        let continuation = web.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "采用这个方案")).firstMatch
        XCTAssertTrue(continuation.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(inputs.count, 1)
        XCTAssertTrue(draft.exists, app.debugDescription)
    }

    func testReplyReview() async throws {
        continueAfterFailure = false
        let title = "设计评审 " + UUID().uuidString.prefix(6)
        _ = try await fixture("/v1/topics/start", body: [
            "project_id": "inspiration", "title": title, "prompt": "先出设计稿，确认后再开发"
        ])
        let app = XCUIApplication()
        try await openWorkspace(app)
        let attention = app.buttons["需要你"].firstMatch
        if attention.exists { attention.tap() }
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS %@", title, "确认设计稿")).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 15), app.debugDescription)
        revealRow(row, in: app)
        row.tap()
        let dismiss = app.buttons["无需回复"].firstMatch
        XCTAssertTrue(dismiss.waitForExistence(timeout: 10), app.debugDescription)
        let image = XCTAttachment(screenshot: app.screenshot())
        image.name = "Reply review"
        image.lifetime = .keepAlways
        add(image)
        dismiss.tap()
        let undo = app.buttons["撤销"].firstMatch
        XCTAssertTrue(undo.waitForExistence(timeout: 8), app.debugDescription)
        undo.tap()
        XCTAssertTrue(dismiss.waitForExistence(timeout: 8))
        let composer = app.textViews["输入消息…"]
        composer.tap()
        composer.typeText("OK")
        app.buttons["发送"].firstMatch.tap()
        XCTAssertTrue(dismiss.waitForNonExistence(timeout: 10))
    }

    func testPairAndOpenWorkspace() async throws {
        continueAfterFailure = false
        let projectName = "Cala Test " + String(UUID().uuidString.prefix(6))
        let project = try await fixture("/v1/projects", body: ["name": projectName, "space_id": "personal"])
        let title = "Review " + projectName
        _ = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        try await openWorkspace(app)
        let needsYou = app.buttons["需要你"].firstMatch
        if needsYou.waitForExistence(timeout: 5) { needsYou.tap() }
        XCTAssertTrue(app.staticTexts["需要你"].firstMatch.waitForExistence(timeout: 15), app.debugDescription)
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "Cala native workspace"
        screenshot.lifetime = .keepAlways
        add(screenshot)
        let review = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(review.exists)
        revealRow(review, in: app)
        review.tap()
        let composer = app.textViews["输入消息…"]
        XCTAssertTrue(composer.waitForExistence(timeout: 10))
        // The title repeats the prompt above its bubble.
        let message = app.webViews.staticTexts.matching(identifier: "approve").element(boundBy: 1)
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        let copy = app.descendants(matching: .any).matching(NSPredicate(format: "label IN %@", ["复制", "Copy"])).firstMatch
        XCTAssertFalse(copy.exists)
        message.press(forDuration: 0.9)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        let selection = XCTAttachment(screenshot: app.screenshot())
        selection.name = "Session prompt copy"
        selection.lifetime = .keepAlways
        add(selection)
        copy.tap()
        composer.tap()
        composer.typeText("Duo draft survives rotation")
        XCTAssertTrue(app.keyboards.firstMatch.exists)
        XCTAssertLessThanOrEqual(app.buttons["立即补充"].frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        XCUIDevice.shared.orientation = .landscapeLeft
        XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
        if app.keyboards.firstMatch.exists {
            XCTAssertLessThanOrEqual(app.buttons["立即补充"].frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        }
        XCUIDevice.shared.orientation = .portrait
        XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
        if ProcessInfo.processInfo.environment["CALA_FOLD_CHECK"] == "1" {
            print("CALA_WAIT_CLOSED", app.webViews.firstMatch.frame)
            let closed = NSPredicate { _, _ in max(app.webViews.firstMatch.frame.width, app.webViews.firstMatch.frame.height) < 800 }
            await fulfillment(of: [expectation(for: closed, evaluatedWith: app)], timeout: 90)
            XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
            print("CALA_WAIT_OPEN", app.webViews.firstMatch.frame)
            await fulfillment(of: [expectation(for: NSPredicate { _, _ in max(app.webViews.firstMatch.frame.width, app.webViews.firstMatch.frame.height) > 900 }, evaluatedWith: app)], timeout: 90)
            XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
            XCTAssertTrue(app.staticTexts[title].firstMatch.exists)
        }
        // Finish editing through the system keyboard accessory, preserving the draft.
        if app.buttons["Done"].exists { app.buttons["Done"].tap() }
        XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
        let allow = app.buttons["允许一次"]
        XCTAssertTrue(allow.waitForExistence(timeout: 10))
        allow.tap()
        XCTAssertTrue(app.staticTexts["Answered approve"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        let duration = app.webViews.buttons.matching(NSPredicate(format: "label CONTAINS %@", "用时")).firstMatch
        XCTAssertTrue(duration.waitForExistence(timeout: 5), app.debugDescription)
        duration.tap()
        let started = app.webViews.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "开始")).firstMatch
        XCTAssertTrue(started.waitForExistence(timeout: 5), app.debugDescription)
        duration.tap()
        XCTAssertTrue(started.waitForNonExistence(timeout: 5))
        let reply = app.staticTexts["Answered approve"].firstMatch
        reply.press(forDuration: 0.9)
        let nativeCopy = app.menuItems.matching(NSPredicate(format: "label IN %@", ["复制", "Copy"])).firstMatch
        XCTAssertTrue(nativeCopy.waitForExistence(timeout: 5), app.debugDescription)
        let range = XCTAttachment(screenshot: app.screenshot())
        range.name = "Session native selection"
        range.lifetime = .keepAlways
        add(range)
        nativeCopy.tap()
        let session = XCTAttachment(screenshot: app.screenshot()); session.name = "Cala native Session"; session.lifetime = .keepAlways; add(session)
        app.terminate()
        app.launch()
        XCTAssertTrue(composer.waitForExistence(timeout: 15), "Restore the last Session after relaunch")
        app.buttons["返回"].firstMatch.tap()
        if app.buttons["工作区导航"].exists { app.buttons["工作区导航"].tap() }
        app.buttons["项目"].firstMatch.tap()
        let projectRow = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", projectName)).firstMatch
        XCTAssertTrue(projectRow.waitForExistence(timeout: 10))
        revealRow(projectRow, in: app)
        projectRow.tap()
        XCTAssertTrue(app.buttons["新建话题"].waitForExistence(timeout: 10))
        app.buttons["新建话题"].tap()
        let intent = app.textViews["你想做什么？"]
        XCTAssertTrue(intent.waitForExistence(timeout: 10))
        intent.tap()
        intent.typeText("question")
        XCTAssertEqual(intent.value as? String, "question")
        let create = app.buttons["创建"]
        XCTAssertTrue(create.isEnabled)
        if app.keyboards.firstMatch.exists {
            XCTAssertLessThanOrEqual(create.frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        }
        create.tap()
        XCTAssertTrue(app.staticTexts["Which option?"].firstMatch.waitForExistence(timeout: 15), app.debugDescription)
        let answer = app.textFields["Which option?"]
        XCTAssertTrue(answer.waitForExistence(timeout: 10))
        answer.tap()
        answer.typeText("Blue")
        XCTAssertEqual(answer.value as? String, "Blue")
        if app.buttons["Done"].exists { app.buttons["Done"].tap() }
        app.buttons["提交"].tap()
        XCTAssertTrue(app.staticTexts["Answered question"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        print("CALA_COMPLETED_FRAME", app.webViews.firstMatch.frame)
    }
}
