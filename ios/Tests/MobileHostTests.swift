import XCTest
import WebKit
@testable import Cala

// Integration fixture: scripts/run-ios-fixture.cjs. Never uses the user's Core.
@MainActor
final class MobileHostTests: XCTestCase {
    private let base = URL(string: "http://127.0.0.1:5165")!
    private func fixture(_ path: String, method: String = "GET", body: [String: Any]? = nil) async throws -> [String: Any] {
        var request = URLRequest(url: URL(string: path, relativeTo: base)!)
        request.httpMethod = method
        request.timeoutInterval = 5
        request.setValue("Bearer cala-mobile-fixture-only-1234567890", forHTTPHeaderField: "Authorization")
        if let body { request.httpBody = try JSONSerialization.data(withJSONObject: body); request.setValue("application/json", forHTTPHeaderField: "Content-Type") }
        let (data, response) = try await URLSession.shared.data(for: request)
        XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200, String(decoding: data, as: UTF8.self))
        return (try JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
    }

    func testWebContentRecoveryReloadsWorkspace() async throws {
        let controller = WorkspaceController()
        let web = try XCTUnwrap(controller.view as? WKWebView)
        func waitForPage(afterTermination: Bool) async throws {
            let check = "Boolean(window.calaMobile && !window.previousDocument)"
            for _ in 0..<100 {
                if (try? await web.evaluateJavaScript(check)) as? Bool == true { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            XCTFail(afterTermination ? "Workspace did not reload" : "Workspace did not load")
        }
        try await waitForPage(afterTermination: false)
        _ = try await web.evaluateJavaScript("window.previousDocument=true")
        controller.webViewWebContentProcessDidTerminate(web)
        try await waitForPage(afterTermination: true)
        let paired = try await web.evaluateJavaScript("window.calaMobile.paired")
        XCTAssertEqual(paired as? Bool, MobileHost().paired)
    }

    func testPhoneLinkRetainsBothEndpoints() throws {
        let host = MobileHost()
        let link = "https://remote.example/mobile#code=A%2BB&host_id=fixture&local_url=http%3A%2F%2Flocal.test%3A4318&remote_url=https%3A%2F%2Fremote.example"
        let invitation = try host.parseInvitation(link)
        XCTAssertEqual(invitation.0.absoluteString, "http://local.test:4318")
        XCTAssertEqual(invitation.1?.absoluteString, "https://remote.example")
        XCTAssertEqual(invitation.2, "fixture")
        XCTAssertEqual(invitation.3, "A+B")
        let legacy = try host.parseInvitation("http://local.test:4318/mobile#code=old")
        XCTAssertEqual(legacy.0.absoluteString, "http://local.test:4318")
        XCTAssertNil(legacy.1)
        XCTAssertNil(legacy.2)
        XCTAssertEqual(legacy.3, "old")
    }

    func testInvitationWithRelayAlsoHasDirectAddresses() throws {
        let text = #"{"qr_payload":{"version":2,"host_id":"cala","local_url":"http://mac.local:4318","remote_url":"https://mac.example","code":"invite","relay":{}}}"#
        let invite = try MobileHost().parseInvitation(text)
        XCTAssertEqual(invite.0.host, "mac.local")
        XCTAssertEqual(invite.1?.host, "mac.example")
        XCTAssertEqual(invite.2, "cala")
        XCTAssertEqual(invite.3, "invite")
    }

    func testShortCodeRegistrationAndReplay() async throws {
        let pair = URL(string: "http://127.0.0.1:8799")!
        guard (try? await URLSession.shared.data(from: pair.appending(path: "v1/pair/health"))) != nil,
              (try? await fixture("/health")) != nil else {
            throw XCTSkip("Start local Cala Pair and the isolated iOS fixture")
        }
        let issued = try await fixture("/v1/pairing/code", method: "POST", body: [:])
        let code = try XCTUnwrap(issued["code"] as? String)
        XCTAssertEqual(code.count, 8)
        let input = ["op": "pair", "invitation": "\(code.prefix(4)) – \(code.suffix(4))", "deviceName": "Short code test"]
        let offline = MobileHost(pairService: URL(string: "http://127.0.0.1:0")!)
        let previous = offline.cacheScope
        do {
            _ = try await offline.handle(input)
            XCTFail("Discovery is offline")
        } catch {
            XCTAssertEqual(error.localizedDescription, "Cala Pair is unavailable. Try again.")
        }
        XCTAssertEqual(offline.cacheScope, previous)
        let host = MobileHost(pairService: pair)
        _ = try await host.handle(input)
        let restored = MobileHost()
        let response = try await restored.handle(["op": "request", "path": "/v1/spaces"])
        XCTAssertEqual(response["status"] as? Int, 200)
        let status = try await fixture("/v1/pairing/code")
        XCTAssertEqual(status["state"] as? String, "paired")
        XCTAssertEqual(status["paired_name"] as? String, "Short code test")
        do {
            _ = try await host.handle(input)
            XCTFail("An invitation can be claimed only once")
        } catch {
            XCTAssertTrue(["Invalid or expired pairing invite", "Code expired or not found"].contains(error.localizedDescription))
        }
        XCTAssertEqual(host.cacheScope, restored.cacheScope)
        let devices = try await fixture("/v1/devices")
        let rows = try XCTUnwrap(devices["devices"] as? [[String: Any]])
        let id = try XCTUnwrap(rows.first { $0["name"] as? String == "Short code test" }?["id"] as? String)
        _ = try await fixture("/v1/devices/\(id)", method: "DELETE")
        _ = try await restored.handle(["op": "request", "path": "/v1/spaces"])
        XCTAssertFalse(MobileHost().paired)
    }

    private func checkRestoredAttachments(projectID: String) async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        let controller = WorkspaceController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let web = try XCTUnwrap(controller.view as? WKWebView)
        func snapshot(_ name: String) async throws {
            // The DOM may already have changed while the previous file list is still on screen.
            try await Task.sleep(for: .milliseconds(300))
            let image = XCTAttachment(image: try await web.takeSnapshot(configuration: nil))
            image.name = name
            image.lifetime = .keepAlways
            add(image)
        }
        func wait(_ expression: String) async throws {
            for _ in 0..<100 {
                if (try? await web.evaluateJavaScript("Boolean(\(expression))")) as? Bool == true { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            let page = try? await web.evaluateJavaScript("document.body.innerText.slice(0,240)")
            XCTFail("Waiting for \(expression) on \(page ?? "")")
            throw NSError(domain: "CalaTest", code: 1)
        }
        func choose(_ names: [String], in form: String = ".session-compose") async throws {
            let list = String(decoding: try JSONEncoder().encode(names), as: UTF8.self)
            _ = try await web.evaluateJavaScript("""
              (() => {
                const input = document.querySelector('\(form) input[type=file]')
                const files = new DataTransfer();
                \(list).forEach((name, i) => files.items.add(new File(['Review notes, draft '+(i+1)], name, {type:'text/plain'})))
                input.files = files.files
                input.dispatchEvent(new Event('change', {bubbles:true}))
              })()
              """)
        }
        func writeDraft(in form: String) async throws {
            _ = try await web.evaluateJavaScript("""
              (() => {
                const input = document.querySelector('\(form) textarea')
                Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(input, 'Review both notes')
                input.dispatchEvent(new Event('input', {bubbles:true}))
              })()
              """)
        }
        let task = "document.querySelector('.mobile-request strong[title=\"Native approval\"]')"
        try await wait(task)
        _ = try await web.evaluateJavaScript("\(task).click()")
        try await wait("document.querySelector('.session-attach')")
        try await writeDraft(in: ".session-compose")
        let enabled = "document.querySelector('.chat-send:enabled')"
        try await wait(enabled)
        let names = ["notes.txt", "notes.txt"] + (1...6).map { "report-\($0).txt" }
        try await choose(names)
        try await wait("document.querySelectorAll('.session-attachment').length === 8")
        controller.webViewWebContentProcessDidTerminate(web)
        let missing = "document.querySelectorAll('.session-attachment .attachment-notice').length"
        try await wait("\(missing) === 8")
        try await wait("document.querySelector('.session-attach:enabled')")
        try await wait("document.querySelector('.session-request')")
        try await snapshot("Restore eight files")
        try await choose(["notes.txt"])
        try await wait("\(missing) === 7")
        let blocked = try await web.evaluateJavaScript("document.querySelector('.chat-send').disabled")
        XCTAssertEqual(blocked as? Bool, true)
        try await snapshot("One of two identical filenames selected")
        try await choose(Array(names.dropFirst().reversed()))
        try await wait("\(missing) === 0")
        try await wait(enabled)
        try await snapshot("All files restored")
        let full = try await web.evaluateJavaScript("document.querySelector('.session-attach').disabled")
        XCTAssertEqual(full as? Bool, true)
        let restored = try await web.evaluateJavaScript("Array.from(document.querySelectorAll('.session-attachment .attachment-name'), e=>e.title)")
        XCTAssertEqual(restored as? [String], names)

        // A new Topic must keep the same eight slots and file order across a WebView reload.
        _ = try await web.evaluateJavaScript("document.querySelector('.session-back').click()")
        try await wait("!document.querySelector('.session-page')")
        _ = try await web.evaluateJavaScript("document.querySelector('.mobile-tabs button:last-child').click()")
        let project = "document.querySelector('[data-reading-id=\"\(projectID)\"] .mobile-project')"
        try await wait(project)
        _ = try await web.evaluateJavaScript("\(project).click()")
        let create = "document.querySelector('.cala-mobile-create')"
        try await wait(create)
        _ = try await web.evaluateJavaScript("\(create).click()")
        let topic = ".topic-create-dialog"
        try await wait("document.querySelector('\(topic) .topic-intent')")
        try await writeDraft(in: topic)
        try await choose(names, in: topic)
        let count = "document.querySelectorAll('.creation-attachment').length"
        try await wait("\(count) === 8")
        controller.webViewWebContentProcessDidTerminate(web)
        try await wait("\(create) && !document.querySelector('\(topic)')")
        _ = try await web.evaluateJavaScript("\(create).click()")
        try await wait("\(count) === 8")
        try await wait("document.querySelector('.topic-intent').value === 'Review both notes'")
        try await wait("document.querySelector('\(topic) button[type=submit]:disabled')")
        try await choose(["unrelated.txt"], in: topic)
        try await wait("document.querySelector('\(topic) [role=alert]')")
        let afterExtra = try await web.evaluateJavaScript(count)
        XCTAssertEqual(afterExtra as? Int, 8)
        try await snapshot("Topic at file limit")
        try await choose(Array(names.reversed()), in: topic)
        try await wait("!document.querySelector('.creation-attachment small')")
        let order = try await web.evaluateJavaScript("Array.from(document.querySelectorAll('.creation-attachment'), e=>e.title)")
        XCTAssertEqual(order as? [String], names)
        try await wait("document.querySelector('.topic-attach-button:disabled') && !document.querySelector('\(topic) [role=alert]')")
        try await wait("document.querySelector('\(topic) button[type=submit]:enabled')")
        try await snapshot("Topic files restored")
    }

    func testPairPersistReadAndRevoke() async throws {
        do { _ = try await fixture("/health") } catch { throw XCTSkip("Run the isolated iOS fixture first") }
        let invitation = try await fixture("/v1/pairing/invites", method: "POST", body: [:])
        let text = String(data: try JSONSerialization.data(withJSONObject: invitation["qr_payload"]!), encoding: .utf8)!
        let host = MobileHost()
        let deviceName = "iOS test " + UUID().uuidString
        _ = try await host.handle(["op": "pair", "invitation": text, "deviceName": deviceName])
        XCTAssertTrue(host.paired)
        let restored = MobileHost()
        XCTAssertTrue(restored.paired, "Pairing must survive a new native host instance")
        let result = try await restored.handle(["op": "request", "path": "/v1/spaces", "method": "GET"])
        XCTAssertEqual(result["status"] as? Int, 200)
        let data = Data(base64Encoded: result["data"] as! String)!
        XCTAssertFalse(data.isEmpty)
        // The paired app reads the same catalog as clients on the execution host.
        let path = "/v1/agents/codex/models?provider_id=chatgpt-pool"
        let direct = try await fixture(path)
        let reply = try await restored.handle(["op": "request", "path": path, "method": "GET"])
        XCTAssertEqual(reply["status"] as? Int, 200)
        let encoded = try XCTUnwrap(reply["data"] as? String)
        let catalog = try JSONSerialization.jsonObject(with: XCTUnwrap(Data(base64Encoded: encoded)))
        XCTAssertEqual(catalog as? NSDictionary, direct as NSDictionary)
        XCTAssertEqual(direct["status"] as? String, "available")
        // Dispatch and complete a real fixture task through the native transport.
        // Let the isolated Core allocate a fresh checkout for the test task.
        let project = try await fixture("/v1/projects", method: "POST", body: ["name": "iOS transport test", "space_id": "personal"])
        let projectID = try XCTUnwrap(project["id"] as? String)
        let started = try await restored.handle(["op": "request", "path": "/v1/topics/start", "method": "POST", "key": UUID().uuidString,
            "body": ["project_id": projectID, "title": "Native approval", "prompt": "approve"]])
        XCTAssertEqual(started["status"] as? Int, 200)
        let startedJSON = try JSONSerialization.jsonObject(with: Data(base64Encoded: started["data"] as! String)!) as! [String: Any]
        let taskID = (startedJSON["task"] as! [String: Any])["id"] as! String
        var requests: [[String: Any]] = []
        for _ in 0..<50 {
            let pending = try await fixture("/v1/tasks/\(taskID)/requests")
            requests = pending["requests"] as? [[String: Any]] ?? []
            if !requests.isEmpty { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        let requestID = try XCTUnwrap(requests.first?["id"] as? String)
        try await checkRestoredAttachments(projectID: projectID)
        let interaction = try XCTUnwrap(requests.first?["interaction"] as? [String: Any])
        let actions = try XCTUnwrap(interaction["actions"] as? [[String: Any]])
        let actionID = try XCTUnwrap(actions.first?["id"] as? String)
        let approved = try await restored.handle(["op": "request", "path": "/v1/tasks/\(taskID)/requests/\(requestID)/respond", "method": "POST",
            "body": ["response": ["kind": "approval", "action_id": actionID]]])
        XCTAssertEqual(approved["status"] as? Int, 200)
        var taskStatus = ""
        for _ in 0..<50 {
            taskStatus = try await fixture("/v1/tasks/\(taskID)")["status"] as? String ?? ""
            if taskStatus == "completed" { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        XCTAssertEqual(taskStatus, "completed")
        do {
            _ = try await restored.handle(["op": "request", "path": "//example.com/v1/spaces"])
            XCTFail("Must not send credentials to a different origin")
        } catch {}
        let devices = try await fixture("/v1/devices")
        let list = devices["devices"] as? [[String: Any]] ?? []
        let device = try XCTUnwrap(list.first(where: { ($0["name"] as? String ?? $0["device_name"] as? String) == deviceName }))
        let id = try XCTUnwrap(device["id"] as? String ?? device["device_id"] as? String)
        _ = try await fixture("/v1/devices/" + id, method: "DELETE")
        let revoked = try await restored.handle(["op": "request", "path": "/v1/spaces", "method": "GET"])
        XCTAssertEqual(revoked["status"] as? Int, 401)
        XCTAssertFalse(restored.paired)
        XCTAssertFalse(MobileHost().paired)
    }
}
