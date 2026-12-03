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
        XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 200)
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
        // Dispatch and complete a real fixture task through the native transport.
        let project = try await fixture("/v1/projects", method: "POST", body: ["name": "iOS transport test", "space_id": "personal", "workdir": "/tmp"])
        let started = try await restored.handle(["op": "request", "path": "/v1/topics/start", "method": "POST", "key": UUID().uuidString,
            "body": ["project_id": project["id"]!, "title": "Native approval", "prompt": "approve"]])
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
