import XCTest
import WebKit
@testable import Cala

// Integration fixture: scripts/run-ios-fixture.cjs. Never uses the user's Core.
@MainActor
final class MobileHostTests: XCTestCase {
    // Pairing.png is a 240px frame from the desktop renderer, with a leading zero.
    func testOpticalPairing() throws {
        let url = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "Pairing", withExtension: "png"))
        let image = try XCTUnwrap(CIImage(contentsOf: url))
        let reader = try XCTUnwrap(PairingReader())
        let background = CIImage(color: .white).cropped(to: CGRect(x: 0, y: 0, width: 640, height: 480))
        let frame = image.transformed(by: CGAffineTransform(translationX: 200, y: 120)).composited(over: background)
        XCTAssertNil(reader.read(background))
        for orientation in [CGImagePropertyOrientation.up, .right, .down, .left] {
            XCTAssertEqual(reader.read(frame.oriented(orientation)), "01234567")
        }
        XCTAssertNil(reader.read(background))
    }

    func testPairingName() {
        XCTAssertEqual(MobileHost.deviceModel(machine: "iPhone19,4"), "iPhone Duo")
        XCTAssertEqual(MobileHost.deviceModel(machine: "iPhone19,1"), "iPhone")
        XCTAssertEqual(MobileHost.deviceModel(machine: "iPad16,3"), "iPad")
    }

    private let base = URL(string: ProcessInfo.processInfo.environment["CALA_UI_FIXTURE_ORIGIN"]
        .flatMap { $0.isEmpty ? nil : $0 } ?? "http://127.0.0.1:5165")!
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

    func testPairingMigration() throws {
        let old: [String: Any] = ["hostID":"book", "deviceID":"first", "token":"one", "localURL":"http://book",
                                   "additional":[["hostID":"mini", "deviceID":"next", "token":"two", "localURL":"http://mini"]]]
        var saved = try Pairings.decode(JSONSerialization.data(withJSONObject: old))
        XCTAssertEqual(saved.hosts.map(\.hostID), ["book", "mini"])
        let scope = try JSONEncoder().encode(["book","first"]).base64EncodedString()
        XCTAssertEqual(saved.scope, scope)
        saved.remove("first")
        let restored = try Pairings.decode(JSONEncoder().encode(saved))
        XCTAssertEqual(restored.scope, scope)
        XCTAssertEqual(restored.hosts.map(\.hostID), ["mini"])
    }

    func testSharedMeshPolicy() throws {
        let root = String(repeating: "a", count: 32)
        let mini = String(repeating: "b", count: 32)
        let third = String(repeating: "c", count: 32)
        let data = try JSONSerialization.data(withJSONObject: [
            "host_id": root, "subject": "owner",
            "targets": [
                ["host_id": mini, "name": "Mac mini", "available": true],
                ["host_id": third, "via": mini, "available": true],
                ["host_id": mini, "via": third, "available": true],
                ["host_id": root, "via": mini, "available": true]
            ]
        ])
        let update = try CalaMesh.discover(data, subject: "owner", saved: [mini])
        XCTAssertEqual(update.keep, [mini])
        XCTAssertTrue(update.introduce.isEmpty)
        let listing = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(update.listing.utf8)) as? [String:Any])
        XCTAssertEqual((listing["targets"] as? [[String:Any]])?.compactMap { $0["host_id"] as? String }, [mini, third])
        let changed = try CalaMesh.discover(data, subject: "previous", saved: [mini])
        XCTAssertTrue(changed.keep.isEmpty)
        XCTAssertEqual(changed.introduce.map(\.host_id), [mini])
        let path = "/v1/workspace/v2/hosts/\(mini)/events?after=42"
        let table = try CalaMesh.merge([listing, ["host_id":mini,"targets":[]]])
        let routes = try CalaMesh.plan(path, table: table, fallback: "", failed: [])
        XCTAssertEqual(routes.map(\.host), [mini, root])
        XCTAssertEqual(routes.map(\.path), ["/v1/events?after=42", path])
        XCTAssertTrue(try CalaMesh.retry("GET", sent: true))
        XCTAssertFalse(try CalaMesh.retry("POST", sent: true))
        XCTAssertTrue(try CalaMesh.retry("POST", sent: false))
        XCTAssertFalse(try CalaMesh.retry("GET", sent: true, status: 403))
        XCTAssertEqual(try CalaMesh.paths(cellular: true, tunnel: true, relay: true), [.tunnel, .lan, .relay])
        XCTAssertThrowsError(try CalaMesh.merge([["host_id":root,"available":false,"targets":[]]]))
    }

    private func control(_ path: String) async throws -> String {
        var r = URLRequest(url: URL(string: "http://127.0.0.1:5176/" + path)!)
        r.httpMethod = "POST"
        let (data, _) = try await URLSession.shared.data(for: r)
        return String(decoding: data, as: UTF8.self)
    }

    func testIntroducedComputerCanForward() async throws {
        guard let offer = try? await control("link/book/invite") else { throw XCTSkip("Run the Mesh fixture") }
        let phone = MobileHost()
        _ = try await phone.handle(["op":"pair", "invitation":offer])
        func get(_ path: String) async throws -> [String: Any] {
            let result = try await phone.handle(["op":"request", "path":path])
            let bytes = try XCTUnwrap(Data(base64Encoded: result["data"] as! String))
            XCTAssertEqual(result["status"] as? Int, 200)
            return try XCTUnwrap(JSONSerialization.jsonObject(with: bytes) as? [String: Any])
        }
        var introduced: String?
        for _ in 0..<40 {
            let directory = try await get("/v1/workspace/v2")
            let targets = try XCTUnwrap(directory["targets"] as? [[String: Any]])
            introduced = targets.first { $0["paired"] as? Bool == false && $0["gateway"] == nil && $0["available"] as? Bool == true }?["host_id"] as? String
            if introduced != nil { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        let mini = try XCTUnwrap(introduced)
        _ = try await control("link/book/down")
        let listing = try await get("/v1/workspace/v2")
        let targets = try XCTUnwrap(listing["targets"] as? [[String: Any]])
        let book = try XCTUnwrap(targets.first { $0["gateway"] as? String == mini }?["host_id"] as? String)
        let board = try await get("/v1/workspace/v2/hosts/\(book)/snapshot")
        XCTAssertEqual((board["device"] as? [String: Any])?["host_id"] as? String, book)
        _ = try await control("link/book/up")
    }

    func testSymmetricFailover() async throws {
        guard let book = try? await control("link/book/invite") else { throw XCTSkip("Run the Mesh fixture") }
        let phone = MobileHost()
        _ = try await phone.handle(["op":"pair", "invitation":book])
        let scope = phone.cacheScope
        _ = try await phone.handle(["op":"addHost", "invitation":try await control("link/mini/invite")])
        func call(_ path: String, _ body: [String: String]? = nil) async throws -> [String: Any] {
            var input: [String: Any] = ["op":"request", "path":path, "scope":scope]
            if let body { input["body"] = body; input["method"] = "POST"; input["key"] = UUID().uuidString }
            let result = try await phone.handle(input)
            let bytes = try XCTUnwrap(Data(base64Encoded: result["data"] as! String))
            XCTAssertEqual(result["status"] as? Int, 200, "\(path) \(String(decoding: bytes, as: UTF8.self).prefix(160))")
            return try XCTUnwrap(JSONSerialization.jsonObject(with: bytes) as? [String: Any])
        }
        func rows() async throws -> [[String: Any]] {
            let directory = try await call("/v1/workspace/v2")
            let hosts = try XCTUnwrap(directory["targets"] as? [[String: Any]])
            XCTAssertEqual(hosts.count, 2)
            return hosts
        }
        for (link, name) in [("book", "MacBook"), ("mini", "Mac mini")] {
            let online = try await rows()
            XCTAssertTrue(online.allSatisfy { $0["paired"] as? Bool == true })
            let id = try XCTUnwrap(online.first { $0["name"] as? String == name }?["host_id"] as? String)
            let other = try XCTUnwrap(online.first { $0["name"] as? String != name }?["host_id"] as? String)
            let route = "/v1/workspace/v2/hosts/\(id)"
            _ = try await control("link/\(link)/down")
            let title = "Via Mesh " + UUID().uuidString
            let write = ["project_id":"inspiration", "title":title, "prompt":"approve"]
            let firstWrite = link == "mini" ? try await call(route + "/topics/start", write) : nil
            // Lose direct access between refreshes. The first GET already
            // has a backup and must still read the original computer.
            let board = try await call(route + "/workspace/spaces/personal/snapshot?cards=true&local=true")
            let projects = try XCTUnwrap(board["projects"] as? [[String: Any]])
            XCTAssertEqual(projects.compactMap { $0["hostId"] as? String }, [id])
            let redirected = try await rows()
            XCTAssertEqual(redirected.first { $0["host_id"] as? String == id }?["gateway"] as? String, other)
            let started: [String: Any]
            if let firstWrite { started = firstWrite } else { started = try await call(route + "/topics/start", write) }
            let task = try XCTUnwrap((started["task"] as? [String: Any])?["id"] as? String)
            _ = try await control("link/\(link)/up")
            let recovered = try await rows()
            XCTAssertTrue(recovered.allSatisfy { $0["gateway"] == nil && $0["paired"] as? Bool == true })
            let snapshot = try await call(route + "/snapshot")
            XCTAssertEqual((snapshot["topics"] as? [[String: Any]])?.filter { $0["title"] as? String == title }.count, 1)
            let result = try await call(route + "/tasks/" + task)
            XCTAssertEqual(result["id"] as? String, task)

            // A gateway error after dispatch must not resubmit the write.
            // The original receipt remains readable via the other computer.
            let key = UUID().uuidString
            _ = try await control("link/\(link)/lose-reply")
            let lost = try await phone.handle(["op":"request", "path":route + "/topics/start",
                "method":"POST", "key":key, "body":["project_id":"inspiration", "title":key, "prompt":"approve"]])
            XCTAssertEqual(lost["status"] as? Int, 502)
            let receipt = try await call(route + "/operations/" + key)
            XCTAssertEqual(receipt["state"] as? String, "finished")
            let confirmed = try await call(route + "/snapshot")
            XCTAssertEqual((confirmed["topics"] as? [[String: Any]])?.filter { $0["title"] as? String == key }.count, 1)
            _ = try await control("link/\(link)/up")
        }
        XCTAssertEqual(MobileHost().cacheScope, scope)
    }

    // A ↔ B already share a Mesh. C is a standalone computer using a one-way grant.
    func testMultiplePairings() async throws {
        guard let offer = try? await control("invite") else { throw XCTSkip("Run the Mesh fixture") }
        let initial = try await control("mini-devices")
        let baseline = try XCTUnwrap(Int(initial))
        let service = "http://127.0.0.1:8799"
        let previous = ProcessInfo.processInfo.environment["CALA_PAIR_URL"]
        setenv("CALA_PAIR_URL", service, 1)
        defer {
            if let previous { setenv("CALA_PAIR_URL", previous, 1) } else { unsetenv("CALA_PAIR_URL") }
        }
        let original = MobileHost()
        _ = try await original.handle(["op":"pair", "invitation":offer, "deviceName":"Multiple pairings"])
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        let controller = WorkspaceController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let web = try XCTUnwrap(controller.view as? WKWebView)
        func wait(_ expr: String) async throws {
            for _ in 0..<120 {
                if (try? await web.evaluateJavaScript("Boolean(\(expr))")) as? Bool == true { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            let page = try? await web.evaluateJavaScript("document.body.innerText.slice(0,400)")
            XCTFail("Waiting for \(expr) on \(page ?? "")")
            throw NSError(domain:"Pairing", code:1)
        }
        func tap(_ selector: String) async throws {
            try await wait("document.querySelector('\(selector)')")
            _ = try await web.evaluateJavaScript("document.querySelector('\(selector)').click()")
        }
        func capture(_ name: String) async throws {
            try await Task.sleep(for: .milliseconds(450))
            let frame = WKSnapshotConfiguration()
            frame.snapshotWidth = 196
            let shot = XCTAttachment(image: try await web.takeSnapshot(configuration: frame))
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
        func addComputer(_ invitation: String) async throws {
            try await tap(".connect-computer")
            try await wait("document.querySelector('#pair-code')")
            _ = try await web.callAsyncJavaScript("""
                const field = document.querySelector('#pair-code')
                Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(field, invitation)
                field.dispatchEvent(new Event('input', {bubbles:true}))
                """, arguments:["invitation":invitation], in:nil, contentWorld:.page)
            try await wait("!document.querySelector('.mobile-intro')")
        }
        try await tap(".mobile-tabs [data-tab=projects]")
        try await wait("document.querySelectorAll('.mobile-project').length === 2")
        try await tap(".mobile-settings")
        try await tap(".settings-advanced > summary")
        try await capture("Add computer setting")
        try await tap(".connect-computer")
        try await wait("document.querySelector('#pair-code')")
        try await capture("Connect another computer")
        try await wait("""
            (() => {
                const field = document.querySelector('#pair-code')
                const box = field.getBoundingClientRect()
                return document.elementFromPoint(box.x + box.width/2,box.y + box.height/2) === field
            })()
            """)
        try await tap(".pair-heading button")
        try await wait("!document.querySelector('.mobile-intro')")
        try await addComputer(control("studio"))
        try await addComputer(control("mini"))
        try await addComputer(control("studio"))
        try await tap(".settings-navigation .settings-back")
        try await wait("document.querySelectorAll('.mobile-project').length === 3 && document.querySelector('.mobile-projects').innerText.includes('Mac Studio')")
        try await capture("Three computers")
        try await tap(".mobile-settings")
        let botChoice = "Array.from(document.querySelectorAll('.agent-picker-label')).find(l=>l.textContent==='Cala Bot')?.parentElement.querySelector('button')"
        try await wait("\(botChoice)?.innerText.includes('MacBook')")
        try await capture("Bot settings")
        _ = try await web.evaluateJavaScript("\(botChoice).click()")
        try await wait("document.querySelectorAll('.choice-menu [role=menuitemradio]').length === 3")
        try await capture("Bot computers")
        try await tap(".choice-menu [aria-checked=true]")
        try await tap(".settings-navigation .settings-back")
        let count = try await control("studio-devices")
        XCTAssertEqual(count, "1")
        let miniCount = try await control("mini-devices")
        XCTAssertEqual(Int(miniCount), baseline + 1)
        let restored = MobileHost()
        XCTAssertEqual(restored.cacheScope, original.cacheScope)
        func directory() async throws -> [String: Any] {
            let result = try await restored.handle(["op":"request", "path":"/v1/workspace/v2"])
            let bytes = try XCTUnwrap(Data(base64Encoded: result["data"] as! String))
            return try XCTUnwrap(JSONSerialization.jsonObject(with: bytes) as? [String:Any])
        }
        let listing = try await directory()
        let hosts = try XCTUnwrap(listing["targets"] as? [[String:Any]])
        XCTAssertEqual(hosts.count, 3)
        XCTAssertTrue(hosts.allSatisfy { $0["paired"] as? Bool == true })
        let checked = try await web.callAsyncJavaScript("""
            const api = window.calaSpaces
            const read = () => api('snapshot', {id:'personal',revision:'old'})
            const board = await read()
            const project = board.projects.find(p => p.deviceName === 'Mac mini')
            const result = await api('startTopic', {hostId:project.hostId,project_id:'inspiration',title:'Direct approval',prompt:'approve'})
            const id = JSON.stringify([project.hostId,result.task.id])
            for(let i=0;i<60;i++){
              const next = await read()
              const requests = next.requests.filter(r=>r.task_id === id)
              if(requests.length) return next.devices.length === 3 && next.projects.length === 3 &&
                new Set(next.projects.map(p=>p.id)).size === 3 && requests.length === 1 &&
                next.tasks.filter(t=>t.id===id).length === 1 && next.topics.filter(t=>t.title==='Direct approval').length === 1
              await new Promise(resolve=>setTimeout(resolve,150))
            }
            return false
            """, arguments:[:], in:nil, contentWorld:.page)
        XCTAssertEqual(checked as? Bool, true)
        // The phone sees all three. Its Bot runs on the MacBook, whose own
        // workspace has only the MacBook and Mac mini.
        let scopeMessage = UUID().uuidString.lowercased()
        let scopeReply = try await web.callAsyncJavaScript("""
            const api = window.calaSpaces
            const {targets} = await api('mesh')
            const studio = targets.find(t => t.name === 'Mac Studio')
            const book = targets.find(t => t.name === 'MacBook')
            const mini = targets.find(t => t.name === 'Mac mini')
            const memory = async () => (await api('botMemory', {space:'personal'})).items
            const isolated = (await memory()).find(m => m.source === studio.host_id && m.key === 'Studio')
            if (!isolated) return 'Missing standalone memory'
            try {
                await api('botForget', {source:isolated.source, revision:isolated.revision})
                return 'Write bypassed the selected computer'
            } catch (error) {
                if (error.status !== 404 && error.status !== 403) throw error
            }
            await api('botRemember', {source:mini.host_id, scope:'space', owner:'personal',
                key:id, kind:'fact', value:'Shared project'})
            const all = await memory()
            if (!all.some(m => m.source === studio.host_id && m.key === 'Studio') ||
                !all.some(m => m.source === mini.host_id && m.key === id)) return 'Mixed memory owners'
            const {flow} = await api('botSend', {id, text:'列出可调度的电脑', space:'personal',
                host:studio.host_id, project:'inspiration', agent:'codex', provider_id:'native-codex', home:true})
            for(let i=0;i<60;i++) {
                const chat = await api('botActivity', {tab:'chat'})
                const reply = chat.items.find(item => item.flow === book.host_id+'~'+flow && item.text?.startsWith('执行设备'))
                if(reply) return reply.text
                await new Promise(resolve=>setTimeout(resolve,150))
            }
            return 'missing reply'
            """, arguments:["id":scopeMessage], in:nil, contentWorld:.page)
        let executors = hosts.filter { $0["name"] as? String != "Mac Studio" }.compactMap { $0["host_id"] as? String }
        XCTAssertEqual(scopeReply as? String, "执行设备：" + executors.sorted().joined(separator: "、"))
        _ = try await control("disconnect")
        let offline = try await directory()
        let live = try XCTUnwrap(offline["targets"] as? [[String:Any]])
        XCTAssertEqual(live.filter { $0["available"] as? Bool == true }.count, 2)
        _ = try await control("restore")
        _ = try await control("revoke-entry")
        _ = try? await web.callAsyncJavaScript("await window.calaSpaces('mesh')", arguments:[:], in:nil, contentWorld:.page)
        try await wait("window.calaMobile.paired && window.calaMobile.scope === '\(original.cacheScope)'")
        try await tap(".mobile-tabs [data-tab=projects]")
        try await wait("document.querySelector('.mobile-projects').innerText.includes('Mac Studio')")
        // The independently authorized mini still has a route to the MacBook.
        let viaMini = try await web.callAsyncJavaScript("""
            const directory = await window.calaSpaces('mesh')
            const book = directory.targets.find(t => t.name === 'MacBook')
            const mini = directory.targets.find(t => t.name === 'Mac mini')
            if (!mini || book?.gateway !== mini.host_id) return JSON.stringify(directory.targets)
            const board = await window.calaSpaces('snapshot', {id:'personal'})
            const sent = await window.calaSpaces('botSend', {id:follow, text:'经 Mac mini 转发', home:true,
                space:'personal', agent:'codex', provider_id:'native-codex'})
            const chat = await window.calaSpaces('botActivity', {tab:'chat'})
            if (new Set(chat.sources).size !== 3) return 'Missing Bot history'
            for (const message of [id, sent.id]) {
                if (chat.items.filter(row => row.id === book.host_id+'~'+message).length !== 1) return 'Wrong owner '+message
            }
            // The mini is both gateway to the MacBook and owner of this object.
            const memory = async () => (await window.calaSpaces('botMemory', {space:'personal'})).items
            const entry = (await memory()).find(m => m.source === mini.host_id && m.key === id)
            await window.calaSpaces('botForget', {source:entry.source, revision:entry.revision})
            if ((await memory()).some(m => m.key === id)) return 'Missing forwarded deletion'
            return board.projects.filter(p=>p.hostId===book.host_id).length === 1 ? 'ok' : JSON.stringify([directory.targets,board.devices])
            """, arguments:["id":scopeMessage, "follow":UUID().uuidString], in:nil, contentWorld:.page)
        XCTAssertEqual(viaMini as? String, "ok")
    }

    // Use smoke_mesh.py --ios. Add --pair and run Cala Pair locally to test eight-digit onboarding.
    func testMesh() async throws {
        guard let offer = try? await control("invite") else { throw XCTSkip("Run the Mesh fixture") }
        let shortCode = offer.count == 8 && offer.allSatisfy(\.isNumber)
        let useIntro = shortCode && !MobileHost().paired
        let pairURL = URL(string: "http://127.0.0.1:8799")!
        if !useIntro {
            _ = try await MobileHost(pairService: pairURL).handle(["op":"pair", "invitation":offer])
        }
        let previousPairURL = ProcessInfo.processInfo.environment["CALA_PAIR_URL"]
        setenv("CALA_PAIR_URL", pairURL.absoluteString, 1)
        defer {
            if let previousPairURL { setenv("CALA_PAIR_URL", previousPairURL, 1) } else { unsetenv("CALA_PAIR_URL") }
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        let controller = WorkspaceController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let web = try XCTUnwrap(controller.view as? WKWebView)
        func wait(_ expr: String) async throws {
            for _ in 0..<120 {
                if (try? await web.evaluateJavaScript("Boolean(\(expr))")) as? Bool == true { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            let page = try? await web.evaluateJavaScript("document.body.innerText.slice(0,300)")
            XCTFail("Waiting for \(expr) on \(page ?? "")")
            throw NSError(domain:"CalaMesh", code:1)
        }
        if useIntro {
            try await wait("document.querySelector('.intro-connect')")
            _ = try await web.evaluateJavaScript("document.querySelector('.intro-connect').click()")
            try await wait("document.querySelector('#pair-code') && document.querySelectorAll('.pair-feedback button').length === 2 && !document.querySelector('.pair-heading .mesh-info')")
            _ = try await web.evaluateJavaScript("""
                (() => {
                  const field=document.querySelector('.pair-sheet input')
                  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(field,'\(offer)')
                  field.dispatchEvent(new Event('input',{bubbles:true}))
                })()
                """)
            try await wait("document.querySelector('.bot-trigger')")
        }
        let primary = MobileHost()
        func call(_ host: MobileHost, _ path: String, _ body: [String: Any]? = nil,
                  key: String = UUID().uuidString) async throws -> [String: Any] {
            var req: [String: Any] = ["op":"request","path":path]
            if let body { req["method"]="POST"; req["body"]=body; req["key"]=key }
            let result = try await host.handle(req)
            let bytes = try XCTUnwrap(Data(base64Encoded: result["data"] as! String))
            XCTAssertEqual(result["status"] as? Int, 200, "\(path) \(String(decoding: bytes, as: UTF8.self).prefix(200))")
            return try JSONSerialization.jsonObject(with: bytes) as? [String: Any] ?? [:]
        }
        let listing = try await call(primary, "/v1/workspace/v2")
        let targets = try XCTUnwrap(listing["targets"] as? [[String: Any]])
        let id = try XCTUnwrap(targets.first { $0["name"] as? String == "Mac mini" }?["host_id"] as? String)
        let book = try XCTUnwrap(targets.first { $0["name"] as? String == "MacBook" }?["host_id"] as? String)
        let bot = "/v1/workspace/v2/hosts/" + book
        let route = "/v1/workspace/v2/hosts/" + id
        let key = UUID().uuidString
        let input = ["project_id":"inspiration","prompt":"approve","title":"iOS \(key.prefix(6))"]
        let created = try await call(primary, route + "/topics/start", input, key:key)
        let task = try XCTUnwrap((created["task"] as? [String: Any])?["id"] as? String)
        let message = "预发布环境 · \(key.prefix(6))"
        let peerMessage = "Mac mini · \(key.prefix(6))"
        _ = try await call(primary, route + "/bot/send", ["id":UUID().uuidString,"text":peerMessage,
             "space":"personal","agent":"codex","provider_id":"native-codex"])
        _ = try await call(primary, bot + "/bot/send", ["id":UUID().uuidString,"text":message,
             "space":"personal","agent":"codex","provider_id":"native-codex"])
        func typeMessage(_ follow: String) async throws {
            try await wait("document.querySelector('.bot-compose textarea')")
            _ = try await web.evaluateJavaScript("""
              (() => {
                const field=document.querySelector('.bot-compose textarea')
                Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(field,'\(follow)')
                field.dispatchEvent(new Event('input',{bubbles:true}))
              })()
              """)
            try await wait("document.querySelector('.bot-compose textarea').value === '\(follow)'")
        }
        func sendMessage(_ follow: String) async throws {
            try await typeMessage(follow)
            try await wait("document.querySelector('.bot-compose .chat-send:enabled')")
            _ = try await web.evaluateJavaScript("document.querySelector('.bot-compose .chat-send').click()")
            try await wait("document.querySelector('.bot-chat-scroll')?.innerText.includes('\(follow)')")
        }
        try await wait("document.querySelector('.bot-trigger')")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        try await wait("document.querySelector('.bot-sheet')?.innerText.includes('\(message)')")
        try await wait("document.querySelector('.bot-sheet').innerText.includes('\(peerMessage)')")
        let reply = "Reply \(key.prefix(6))"
        let replyOwner = try await web.callAsyncJavaScript("""
            const api = window.calaSpaces
            const chat = await api('botActivity', {tab:'chat'})
            const other = chat.items.find(row => row.text === peer)
            const sent = await api('botSend', {id, text, source:book, flow:other.flow, reference:other.id})
            const next = await api('botActivity', {tab:'chat'})
            return next.items.filter(row => row.text === text && row.flow === other.flow && row.owner === mini).length
            """, arguments:["id":UUID().uuidString, "peer":peerMessage, "text":reply, "book":book, "mini":id],
            in:nil, contentWorld:.page)
        XCTAssertEqual(replyOwner as? Int, 1)
        _ = try await call(primary, bot + "/bot/send", ["id":UUID().uuidString,"text":"fixture-stream",
             "space":"personal","agent":"codex","provider_id":"native-codex"])
        try await wait("document.querySelector('[data-stream]')?.innerText.includes('正在整理结果。')")
        try await wait("!document.querySelector('[data-stream]') && document.querySelector('.bot-chat-scroll')?.innerText.includes('完成')")
        let linked = "document.querySelectorAll('.bot-linked-task[data-pending=true]')"
        let previous = try await web.evaluateJavaScript(linked + ".length") as? Int ?? 0
        try await sendMessage("让 Mac mini 跑回归测试")
        try await wait("\(linked).length > \(previous) && Array.from(\(linked)).some(item=>item.innerText.includes('Mac mini'))")
        try await wait("document.querySelector('.bot-chat-scroll')?.innerText.includes('已在 Mac mini 上启动回归测试')")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-compose textarea').blur()")
        try await Task.sleep(for: .milliseconds(400))
        let image = XCTAttachment(image: try await web.takeSnapshot(configuration:nil))
        image.name = "iOS Mesh Bot"; image.lifetime = .keepAlways; add(image)
        _ = try await web.evaluateJavaScript("document.querySelector('.ios-bot-nav [data-pane=pulse]').click()")
        let activityRow = "Array.from(document.querySelectorAll('.bot-activity-rows .bot-job')).find(row=>row.textContent.includes('Mesh regression'))"
        try await wait("\(activityRow)?.querySelector('.bot-task-device svg')")
        try await wait("\(activityRow)?.querySelector('.bot-activity-title')?.textContent === 'Mesh regression'")
        try await wait("\(activityRow)?.querySelector('.bot-activity-meta')?.textContent === 'Inspiration·Mac mini'")
        try await Task.sleep(for: .milliseconds(400))
        let overview = XCTAttachment(image: try await web.takeSnapshot(configuration: nil))
        overview.name = "iOS Mesh Activity"; overview.lifetime = .keepAlways; add(overview)
        _ = try await web.evaluateJavaScript("\(activityRow).click()")
        try await wait("document.querySelector('.session-request')")
        _ = try await web.evaluateJavaScript("document.querySelector('.session-back').click()")
        try await wait("document.querySelector('.mobile-tabs [data-tab=projects]')")
        _ = try await web.evaluateJavaScript("document.querySelector('.mobile-tabs [data-tab=projects]').click()")
        if shortCode {
            func tap(_ selector: String) async throws {
                let element = "document.querySelector('\(selector)')"
                try await wait(element)
                _ = try await web.evaluateJavaScript("\(element).click()")
            }
            try await tap(".mobile-settings")
            try await tap(".settings-advanced > summary")
            try await tap(".settings-advanced button[aria-haspopup=dialog]")
            let codeCells = "document.querySelectorAll('.remote-code-display .pairing-code-cell').length === 8"
            try await wait(codeCells)
            let selected = "document.querySelector('.pair-mode button[aria-pressed=true]')?.innerText"
            try await wait("\(selected) === 'Cala Mesh'")
            try await Task.sleep(for: .milliseconds(320))
            let sheet = XCTAttachment(image: try await web.takeSnapshot(configuration:nil))
            sheet.name = "iOS invite"; sheet.lifetime = .keepAlways; add(sheet)
            try await tap(".pair-modes .mesh-info")
            try await wait("document.querySelector('.mesh-help')?.innerText.includes('Cala Mesh')")
            try await wait("document.querySelectorAll('.mesh-help .pair-flow').length === 2")
            try await wait("""
                matchMedia('(prefers-reduced-motion: reduce)').matches || (() => {
                    const flow = document.querySelector('.pair-flow:last-of-type')
                    const pulse = flow.querySelector('.pair-signal')
                    const link = flow.querySelector('.pair-link').getBoundingClientRect()
                    const dot = pulse.querySelector('circle:last-child').getBoundingClientRect()
                    const progress = (dot.x + dot.width / 2 - link.x) / link.width
                    return progress > 0.35 && progress < 0.7 && Number(getComputedStyle(pulse).opacity) > 0.9
                })()
                """)
            let help = XCTAttachment(image: try await web.takeSnapshot(configuration:nil))
            help.name = "iOS pairing info"; help.lifetime = .keepAlways; add(help)
            try await tap(".pair-modes .mesh-info")
            try await wait("!document.querySelector('.mesh-help')")
            try await tap(".pair-mode:last-child button")
            try await wait("\(codeCells) && \(selected) !== 'Cala Mesh'")
            let single = try await call(primary, "/v1/pairing/code")
            XCTAssertEqual(single["mesh"] as? Bool, false)
            try await tap(".remote-connect .remote-actions button:last-child")
            try await wait("!document.querySelector('.remote-connect')")
            try await tap(".settings-navigation .settings-back")
        }
        let project = "Array.from(document.querySelectorAll('.mobile-project')).find(p=>p.innerText.includes('Mac mini'))"
        try await wait(project)
        _ = try await web.evaluateJavaScript("\(project).click()")
        try await wait("document.querySelector('.cala-mobile-create')")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        let contextual = "Project context \(key.prefix(6))"
        try await sendMessage(contextual)
        let home = try await call(primary, bot + "/workspace/activity?tab=chat")
        XCTAssertTrue((home["items"] as? [[String:Any]])?.contains { $0["text"] as? String == contextual } == true)
        _ = try await web.evaluateJavaScript("document.querySelector('.ios-bot-nav > button').click()")
        _ = try await web.evaluateJavaScript("document.querySelector('.cala-mobile-create').click()")
        try await wait("document.querySelector('.topic-create-dialog .topic-destination')?.innerText.includes('Mac mini')")
        let title = "Run \(key.prefix(8))"
        _ = try await web.evaluateJavaScript("""
          (() => {
            const field=document.querySelector('.topic-create-dialog textarea')
            Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(field,'\(title)')
            field.dispatchEvent(new Event('input',{bubbles:true}))
          })()
          """)
        try await wait("document.querySelector('.topic-create-dialog .form-submit:enabled')")
        _ = try await web.evaluateJavaScript("document.querySelector('.topic-create-dialog .form-submit').click()")
        try await wait("!document.querySelector('.topic-create-dialog')")
        let board = try await call(primary,route + "/snapshot")
        XCTAssertTrue((board["topics"] as? [[String:Any]])?.contains { $0["title"] as? String == title } == true)
        _ = try await web.evaluateJavaScript("document.querySelector('.session-back')?.click()")
        _ = try await control("disconnect")
        let restored = MobileHost()
        XCTAssertEqual(restored.cacheScope, primary.cacheScope)
        let directory = try await call(restored,"/v1/workspace/v2")
        XCTAssertEqual(directory["default_host"] as? String, id)
        let replay = try await call(restored, route + "/topics/start", input, key:key)
        XCTAssertEqual((replay["task"] as? [String: Any])?["id"] as? String, task)
        let read = try await call(restored, route + "/tasks/\(task)/requests")
        let req = try XCTUnwrap((read["requests"] as? [[String: Any]])?.first)
        let interaction = try XCTUnwrap(req["interaction"] as? [String: Any])
        let action = try XCTUnwrap((interaction["actions"] as? [[String: Any]])?.first?["id"] as? String)
        _ = try await call(restored, route + "/tasks/\(task)/requests/\(req["id"]!)/respond",
                           ["response":["kind":"approval","action_id":action]])
        var status = ""
        for _ in 0..<60 {
            status = try await call(restored, route+"/tasks/"+task)["status"] as? String ?? ""
            if status == "completed" { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        XCTAssertEqual(status,"completed")
        _ = try await web.evaluateJavaScript("window.previousDocument=true")
        controller.webViewWebContentProcessDidTerminate(web)
        try await wait("!window.previousDocument && document.querySelector('.bot-trigger')")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        try await wait("document.querySelector('.bot-sheet')?.innerText.includes('\(message)')")
        try await wait("document.querySelector('.bot-error')")
        try await wait("document.querySelector('.bot-sheet').innerText.includes('\(peerMessage)')")
        let draft = "Book draft \(key.prefix(6))"
        try await typeMessage(draft)
        try await wait("document.querySelector('.bot-compose .chat-send:disabled')")
        func switchBot(from: String, to: String) async throws {
            _ = try await web.evaluateJavaScript("document.querySelector('.ios-bot-nav > button').click()")
            _ = try await web.evaluateJavaScript("document.querySelector('.mobile-settings').click()")
            let choice = "Array.from(document.querySelectorAll('.agent-picker-label')).find(l=>l.textContent==='Cala Bot')?.parentElement.querySelector('button')"
            try await wait("\(choice)?.innerText.includes('\(from)')")
            _ = try await web.evaluateJavaScript("\(choice).click()")
            let item = "Array.from(document.querySelectorAll('.choice-menu [role=menuitemradio]')).find(item=>item.innerText.includes('\(to)'))"
            try await wait(item)
            _ = try await web.evaluateJavaScript("\(item).click()")
            try await wait("\(choice)?.innerText.includes('\(to)')")
            _ = try await web.evaluateJavaScript("document.querySelector('.settings-navigation .settings-back').click()")
        }
        try await switchBot(from:"MacBook", to:"Mac mini")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        try await wait("document.querySelector('.bot-sheet')?.innerText.includes('\(peerMessage)')")
        try await wait("document.querySelector('.bot-compose textarea')?.value === ''")
        _ = try await control("restore")
        _ = try await web.evaluateJavaScript("window.previousDocument=true")
        controller.webViewWebContentProcessDidTerminate(web)
        try await wait("!window.previousDocument && document.querySelector('.bot-trigger')")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        try await wait("document.querySelector('.bot-sheet')?.innerText.includes('\(peerMessage)')")
        try await wait("document.querySelector('.bot-sheet').innerText.includes('\(message)')")
        let follow = "Follow \(key.prefix(6))"
        try await sendMessage(follow)
        let activity = try await call(restored,route + "/workspace/activity?tab=chat")
        let rows = try XCTUnwrap(activity["items"] as? [[String: Any]])
        XCTAssertEqual(rows.filter { $0["text"] as? String == follow }.count,1)
        try await switchBot(from:"Mac mini", to:"MacBook")
        _ = try await web.evaluateJavaScript("document.querySelector('.bot-trigger').click()")
        try await wait("document.querySelector('.bot-compose textarea')?.value === '\(draft)'")
        try await wait("document.querySelector('.bot-sheet')?.innerText.includes('\(contextual)')")
        try await wait("document.querySelector('.bot-sheet').innerText.includes('\(follow)')")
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

    func testInvitationLinkWithoutPairService() async throws {
        XCTAssertNotNil(Bundle.main.url(forResource: "pair-urls", withExtension: "txt"))
        guard (try? await fixture("/health")) != nil else { throw XCTSkip("Start the isolated iOS fixture") }
        let issued = try await fixture("/v1/pairing/code", method: "POST", body: [:])
        guard let link = issued["link"] as? String else { throw XCTSkip("Run the fixture with CALA_PAIR_URL empty") }
        XCTAssertNil(issued["code"] as? String)
        XCTAssertTrue(link.hasPrefix("cala://pair#"))
        let offline = MobileHost(pairService: URL(string: "http://127.0.0.1:0")!)
        let input = ["op": "pair", "invitation": link, "deviceName": "Link test"]
        _ = try await offline.handle(input)
        let status = try await fixture("/v1/pairing/code")
        XCTAssertEqual(status["state"] as? String, "paired")
        XCTAssertNil(status["link"] as? String)
        do {
            _ = try await offline.handle(input)
            XCTFail("The link was already claimed")
        } catch {
            XCTAssertEqual(error.localizedDescription, "Invalid or expired pairing invite")
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        let controller = WorkspaceController()
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        let web = try XCTUnwrap(controller.view as? WKWebView)
        func tap(_ selector: String) async throws {
            for _ in 0..<100 {
                let result = try? await web.evaluateJavaScript("""
                    (() => {
                      const el=document.querySelector('\(selector)')
                      if (!el) return false
                      el.click()
                      return true
                    })()
                    """)
                if result as? Bool == true { return }
                try await Task.sleep(for: .milliseconds(100))
            }
            XCTFail("Missing \(selector)")
        }
        try await tap(".mobile-tabs [data-tab=projects]")
        try await tap(".mobile-settings")
        try await tap(".settings-advanced > summary")
        try await tap(".settings-advanced button[aria-haspopup=dialog]")
        try await tap(".remote-code-display .remote-invite-link")
        let truncated = try await web.evaluateJavaScript("""
            (() => {
              const el=document.querySelector('.remote-code-display .remote-invite-link')
              return el.textContent.startsWith('cala://pair#') && el.scrollWidth > el.clientWidth
                  && getComputedStyle(el).textOverflow === 'ellipsis'
            })()
            """)
        XCTAssertEqual(truncated as? Bool, true)
        try await tap(".remote-connect .remote-actions button:last-child")
        let devices = try await fixture("/v1/devices")
        let rows = try XCTUnwrap(devices["devices"] as? [[String: Any]])
        let id = try XCTUnwrap(rows.first { $0["name"] as? String == "Link test" }?["id"] as? String)
        _ = try await fixture("/v1/devices/\(id)", method: "DELETE")
        _ = try await offline.handle(["op": "request", "path": "/v1/spaces"])
        XCTAssertFalse(MobileHost().paired)
    }

    func testShortCodeRegistrationAndReplay() async throws {
        let pair = URL(string: "http://127.0.0.1:8799")!
        guard (try? await URLSession.shared.data(from: pair.appending(path: "v1/pair/health"))) != nil,
              (try? await fixture("/health")) != nil else {
            throw XCTSkip("Start local Cala Pair and the isolated iOS fixture")
        }
        let issued = try await fixture("/v1/pairing/code", method: "POST", body: [:])
        XCTAssertNil(issued["link"] as? String)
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
        _ = try await web.evaluateJavaScript("document.querySelector('.mobile-tabs [data-tab=projects]').click()")
        let project = "Array.from(document.querySelectorAll('[data-reading-id]')).find(el=>el.dataset.readingId.includes('\(projectID)'))?.querySelector('.mobile-project')"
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

    func testLegacyDeviceRefreshOnReconnect() async throws {
        do { _ = try await fixture("/health") } catch { throw XCTSkip("Run the isolated iOS fixture first") }
        let invitation = try await fixture("/v1/pairing/invites", method: "POST", body: [:])
        let data = try JSONSerialization.data(withJSONObject: invitation["qr_payload"]!)
        let existing = try await fixture("/v1/devices")["devices"] as! [[String: Any]]
        let ids = Set(existing.compactMap { $0["id"] as? String })
        let original = MobileHost()
        _ = try await original.handle(["op": "pair", "invitation": String(decoding: data, as: UTF8.self),
                                       "deviceName": "Cala iPhone"])
        let before = try await fixture("/v1/devices")["devices"] as! [[String: Any]]
        let id = try XCTUnwrap(before.compactMap { $0["id"] as? String }.first { !ids.contains($0) })
        let restored = MobileHost()
        for _ in 0..<2 {
            restored.reconnect()
            let result = try await restored.handle(["op": "request", "path": "/v1/spaces"])
            XCTAssertEqual(result["status"] as? Int, 200)
            let after = try await fixture("/v1/devices")["devices"] as! [[String: Any]]
            XCTAssertEqual(after.count, before.count)
            let device = try XCTUnwrap(after.first { $0["id"] as? String == id })
            XCTAssertEqual(device["name"] as? String, MobileHost.deviceModel)
            XCTAssertEqual(device["online"] as? Bool, true)
            XCTAssertEqual(device["mobile_model"] as? String, MobileHost.deviceModel)
        }
        _ = try await fixture("/v1/devices/" + id, method: "DELETE")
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
        let project = try await fixture("/v1/projects", method: "POST", body: ["name": "Cala Test", "space_id": "personal"])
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
