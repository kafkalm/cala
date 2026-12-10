import XCTest

@MainActor
final class WorkspaceTests: XCTestCase {
    private var fixtureOrigin: String {
        let value = ProcessInfo.processInfo.environment["CALA_UI_FIXTURE_ORIGIN"] ?? ""
        return value.isEmpty ? "http://127.0.0.1:5165" : value
    }

    private func fixture(_ path: String, body: [String: Any]? = nil, origin: String? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: (origin ?? fixtureOrigin) + path)!)
        request.httpMethod = body == nil ? "GET" : "POST"
        request.setValue("Bearer cala-mobile-fixture-only-1234567890", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        if let body { request.httpBody = try JSONSerialization.data(withJSONObject: body) }
        let (data, response) = try await URLSession.shared.data(for: request)
        XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200, (response as? HTTPURLResponse)?.statusCode == 200 ? "" : String(decoding: data, as: UTF8.self))
        return try JSONSerialization.jsonObject(with: data) as! [String: Any]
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

    func testFloatingGoToWithKeyboard() async throws {
        let app = XCUIApplication()
        app.launch()
        if app.buttons["配对"].waitForExistence(timeout: 2) {
            let invite = try await fixture("/v1/pairing/invites", body: [:])
            let payload = try XCTUnwrap(invite["qr_payload"] as? [String: Any])
            let code = try XCTUnwrap(payload["code"] as? String)
            let field = app.textFields.firstMatch
            field.tap()
            field.typeText(fixtureOrigin + "/mobile#code=" + code)
            app.buttons["配对"].tap()
        }
        let trigger = app.buttons["Go To…"]
        if !trigger.waitForExistence(timeout: 2) {
            let back = app.buttons["返回"].firstMatch
            if back.waitForExistence(timeout: 10) { back.tap() }
            let projects = app.buttons["返回项目"].firstMatch
            if projects.exists { projects.tap() }
        }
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
        create.tap()
        XCTAssertEqual(app.textViews["任务描述"].firstMatch.value as? String, "Cache")
    }

    func testOfflineSessionRelaunch() async throws {
        guard ProcessInfo.processInfo.environment["CALA_CACHE_NETWORK_TEST"] == "1" else {
            throw XCTSkip("Requires the switchable localhost cache fixture")
        }
        continueAfterFailure = false
        _ = try await fixture("/fixture/network/online", body: [:])
        let title = "Cache " + UUID().uuidString.prefix(6)
        let project = try await fixture("/v1/projects", body: ["name": "Cache fixture project", "space_id": "personal"])
        let started = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let app = XCUIApplication()
        app.launch()
        let field = app.textFields.firstMatch
        if field.waitForExistence(timeout: 3) && !app.textViews["输入消息…"].exists {
            let invitation = try await fixture("/v1/pairing/invites", body: [:])
            let code = try XCTUnwrap((invitation["qr_payload"] as? [String: Any])?["code"] as? String)
            field.tap()
            field.typeText(fixtureOrigin + "/mobile#code=" + code)
            app.buttons["配对"].tap()
        }
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        do {
            let back = app.buttons["返回"].firstMatch
            if back.exists { back.tap() }
            let nav = app.buttons["工作区导航"].firstMatch
            if nav.exists { nav.tap() }
            let attention = app.buttons["需要你"].firstMatch
            if attention.exists { attention.tap() }
        }
        XCTAssertTrue(row.waitForExistence(timeout: 20),app.debugDescription)
        row.tap()
        let allow = app.buttons["Allow once"]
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

    func testLongProjectListRetainsPositionOnReturn() async throws {
        continueAfterFailure = false
        let prefix = "Scroll " + UUID().uuidString.prefix(6) + " "
        for index in 1...48 {
            _ = try await fixture("/v1/projects", body: [
                "name": prefix + String(format: "%02d", index),
                "space_id": "personal"
            ])
        }
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        app.launch()
        let field = app.textFields.firstMatch
        if field.waitForExistence(timeout: 4) {
            let invite = try await fixture("/v1/pairing/invites", body: [:])
            let payload = try XCTUnwrap(invite["qr_payload"] as? [String: Any])
            let code = try XCTUnwrap(payload["code"] as? String)
            field.tap()
            field.typeText(fixtureOrigin + "/mobile#code=" + code)
            app.buttons["配对"].tap()
        }
        let sessionBack = app.buttons["返回"].firstMatch
        if sessionBack.waitForExistence(timeout: 3) { sessionBack.tap() }
        let boardBack = app.buttons["返回项目"].firstMatch
        if boardBack.exists { boardBack.tap() }
        let projects = app.buttons["项目"].firstMatch
        XCTAssertTrue(projects.waitForExistence(timeout: 15))
        projects.tap()
        let web = app.webViews.firstMatch
        let rows = web.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Scroll "))
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 15))
        func visibleRows() -> [XCUIElement] {
            let region = web.frame.insetBy(dx: 0, dy: 85)
            return rows.allElementsBoundByIndex.filter { region.contains($0.frame) && $0.isHittable }
        }
        let initial = Set(visibleRows().map(\.label))
        XCTAssertFalse(initial.isEmpty)
        for _ in 0..<3 { web.swipeUp(velocity: .slow) }
        let middle = visibleRows()
        let anchor = try XCTUnwrap(middle.first { !initial.contains($0.label) })
        let label = anchor.label
        let y = anchor.frame.minY
        anchor.tap()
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

    func testPairAndOpenWorkspace() async throws {
        continueAfterFailure = false
        let projectName = "Cala UI " + String(UUID().uuidString.prefix(6))
        let project = try await fixture("/v1/projects", body: ["name": projectName, "space_id": "personal"])
        let title = "Review " + projectName
        _ = try await fixture("/v1/topics/start", body: ["project_id": project["id"]!, "title": title, "prompt": "approve"])
        let invitation = try await fixture("/v1/pairing/invites", body: [:])
        let payload = invitation["qr_payload"] as! [String: Any]
        let link = fixtureOrigin + "/mobile#code=" + (payload["code"] as! String)
        let app = XCUIApplication()
        XCUIDevice.shared.orientation = .portrait
        app.launch()
        let field = app.textFields.firstMatch
        if field.waitForExistence(timeout: 4) {
            field.tap()
            field.typeText(link)
            app.buttons["配对"].tap()
        }
        let sessionBack = app.buttons["返回"].firstMatch
        if sessionBack.waitForExistence(timeout: 2) { sessionBack.tap() }
        let boardBack = app.buttons["返回项目"].firstMatch
        if boardBack.exists { boardBack.tap() }
        let needsYou = app.buttons["需要你"].firstMatch
        if needsYou.waitForExistence(timeout: 5) { needsYou.tap() }
        XCTAssertTrue(app.staticTexts["需要你"].firstMatch.waitForExistence(timeout: 15), app.debugDescription)
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = "Cala native workspace"
        screenshot.lifetime = .keepAlways
        add(screenshot)
        let review = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(review.exists)
        review.tap()
        let composer = app.textViews["输入消息…"]
        XCTAssertTrue(composer.waitForExistence(timeout: 10))
        composer.tap()
        composer.typeText("Duo draft survives rotation")
        XCTAssertTrue(app.keyboards.firstMatch.exists)
        XCTAssertLessThanOrEqual(app.buttons["Steer"].frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
        XCUIDevice.shared.orientation = .landscapeLeft
        XCTAssertEqual(composer.value as? String, "Duo draft survives rotation")
        if app.keyboards.firstMatch.exists {
            XCTAssertLessThanOrEqual(app.buttons["Steer"].frame.maxY, app.keyboards.firstMatch.frame.minY + 2)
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
        let allow = app.buttons["Allow once"]
        XCTAssertTrue(allow.waitForExistence(timeout: 10))
        allow.tap()
        XCTAssertTrue(app.staticTexts["Answered approve"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        let session = XCTAttachment(screenshot: app.screenshot()); session.name = "Cala native Session"; session.lifetime = .keepAlways; add(session)
        app.terminate()
        app.launch()
        XCTAssertTrue(composer.waitForExistence(timeout: 15), "Restore the last Session after relaunch")
        app.buttons["返回"].firstMatch.tap()
        if app.buttons["工作区导航"].exists { app.buttons["工作区导航"].tap() }
        app.buttons["项目"].firstMatch.tap()
        let projectRow = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", projectName)).firstMatch
        XCTAssertTrue(projectRow.waitForExistence(timeout: 10))
        for _ in 0..<12 where projectRow.frame.maxY > app.webViews.firstMatch.frame.maxY - 80 {
            app.webViews.firstMatch.swipeUp()
        }
        projectRow.tap()
        XCTAssertTrue(app.buttons["新建 Topic"].waitForExistence(timeout: 10))
        app.buttons["新建 Topic"].tap()
        let intent = app.textViews["任务描述"]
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
