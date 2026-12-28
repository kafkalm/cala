import Foundation
import Security
import Network
import UIKit

struct PairingRecord: Codable {
    let hostID: String
    let localURL: URL
    let remoteURL: URL?
    let deviceID: String
    let token: String
    var relay: RelayOffer?
    var subject: String?
    var name: String?
    var peers: [PairingRecord]?
}

enum HostError: LocalizedError {
    case message(String)
    var errorDescription: String? { if case .message(let value) = self { return value }; return nil }
}

// Redirects must never forward a paired device's credentials to another host.
final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) { completionHandler(nil) }
}

@MainActor
final class MobileHost {
    private var record: PairingRecord?
    private let pairServices: [URL]
    private var endpoint: URL?
    private var channels: [URL: MeshChannel] = [:]
    private var directEndpoints: [String: URL] = [:]
    private var nextIntroduction: [String: Date] = [:]
    private var cellular = false
    private let monitor = NWPathMonitor()
    private let delegate = NoRedirect()
    private lazy var session = URLSession(configuration: .ephemeral, delegate: delegate, delegateQueue: nil)
    private let key: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "now.cala.mobile", kSecAttrAccount as String: "paired-host"]
    var paired: Bool { record != nil }

    var cacheScope: String {
        guard let record else { return "" }
        return (try? JSONEncoder().encode([record.hostID, record.deviceID]).base64EncodedString()) ?? ""
    }

    init(pairService: URL? = nil) {
        if let pairService {
            pairServices = [pairService]
        } else if let configured = ProcessInfo.processInfo.environment["CALA_PAIR_URL"] {
            pairServices = configured.isEmpty ? [] : [URL(string: configured)].compactMap { $0 }
        } else {
            let defaults = Bundle.main.url(forResource: "pair-urls", withExtension: "txt")
                .flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? ""
            pairServices = defaults.split(whereSeparator: \.isNewline).compactMap { URL(string: String($0)) }
        }
        record = savedPairing()
        observeNetwork()
    }

    private func savedPairing() -> PairingRecord? {
        var query = key
        query[kSecReturnData as String] = true
        var data: CFTypeRef?
        if SecItemCopyMatching(query as CFDictionary, &data) == errSecSuccess, let data = data as? Data {
            return try? JSONDecoder().decode(PairingRecord.self, from: data)
        }
        return nil
    }

    private func observeNetwork() {
        monitor.pathUpdateHandler = { [weak self] path in
            Task { @MainActor in self?.cellular = path.usesInterfaceType(.cellular); self?.reconnect() }
        }
        monitor.start(queue: DispatchQueue(label: "now.cala.network"))
    }

    deinit { monitor.cancel() }

    func reconnect() {
        if let endpoint { channels[endpoint] = nil }
        for url in directEndpoints.values { channels[url] = nil }
        endpoint = nil
        directEndpoints.removeAll()
    }

    private func save(_ value: PairingRecord) throws {
        let data = try JSONEncoder().encode(value)
        var status = SecItemUpdate(key as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var item = key
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(item as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw HostError.message("无法保存配对：\(status)") }
        record = value
    }

    private func send(_ base: URL, path: String, method: String = "GET", body: Any? = nil, token: String? = nil, key: String? = nil, timeout: TimeInterval = 15) async throws -> (Data, HTTPURLResponse) {
        guard path.hasPrefix("/"), !path.hasPrefix("//"), let url = URL(string: path, relativeTo: base)?.absoluteURL,
              url.scheme == base.scheme, url.host == base.host, url.port == base.port else { throw HostError.message("Invalid API path") }
        var request = URLRequest(url: url)
        request.httpMethod = method
        // Allow Core to finish its 30-second subscription lookup, including relayed requests.
        let route = path.prefix { $0 != "?" }
        let lookup = route.hasSuffix("/providers/usage") || route.hasSuffix("/agents/codex/models")
        request.timeoutInterval = lookup ? 60 : timeout
        request.cachePolicy = .reloadIgnoringLocalCacheData
        if let token {
            request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
            request.setValue(Self.deviceModel, forHTTPHeaderField: "X-Cala-Device-Model")
        }
        if let key { request.setValue(key, forHTTPHeaderField: "Idempotency-Key") }
        if let body, !(body is NSNull) {
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        let (data, response) = try await (channels[base]?.http ?? session).data(for: request)
        guard let response = response as? HTTPURLResponse else { throw HostError.message("Invalid host response") }
        return (data, response)
    }

    private func identity(_ url: URL) async throws -> String {
        let (data, response) = try await send(url, path: "/v1/pairing/host", timeout: 3)
        guard response.statusCode == 200, let object = try JSONSerialization.jsonObject(with: data) as? [String: Any], let id = object["host_id"] as? String else { throw HostError.message("无法识别 Cala 主机") }
        return id
    }

    private func locate(local: URL, remote: URL?, relay: RelayOffer?, expected: String?) async throws -> (URL,String) {
        var paths: [URL?] = (cellular ? [remote,local] : [local,remote]).compactMap { $0 }
        if relay != nil { paths.append(nil) }
        for path in paths {
            var channelURL: URL?
            do {
                let base: URL
                if let relay {
                    let channel = try MeshChannel(relay, via: path)
                    base = try await channel.start()
                    channels[base] = channel
                    channelURL = base
                } else if let path { base = path } else { continue }
                let id = try await identity(base)
                if expected == nil || expected == id { return (base,id) }
            } catch { try Task.checkCancellation() }
            if let channelURL { channels[channelURL] = nil }
        }
        throw HostError.message("暂时无法连接 Cala 主机")
    }

    private func selectEndpoint(_ record: PairingRecord) async throws -> URL {
        try await locate(local:record.localURL,remote:record.remoteURL,relay:record.relay,expected:record.hostID).0
    }

    private func connectedEndpoint(_ record: PairingRecord) async throws -> URL {
        if let endpoint { return endpoint }
        let url = try await selectEndpoint(record)
        endpoint = url
        return url
    }

    private func origin(_ text: String, remote: Bool = false) throws -> URL {
        guard let url = URL(string: text), let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.host != nil, parts.user == nil, parts.password == nil,
              remote ? parts.scheme == "https" : ["http", "https"].contains(parts.scheme ?? "") else { throw HostError.message("Invalid or expired pairing invite") }
        return url
    }

    func parseInvitation(_ text: String) throws -> (URL, URL?, String?, String) {
        let local: URL, remote: URL?, expected: String?, code: String
        if let object = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any] {
            let payload = object["qr_payload"] as? [String: Any] ?? object
            // Version 2 adds a relay offer alongside the same LAN and HTTPS endpoints.
            guard let version = payload["version"] as? Int, [1, 2].contains(version),
                  let url = payload["local_url"] as? String, let value = payload["code"] as? String,
                  let hostID = payload["host_id"] as? String else { throw HostError.message("Invalid or expired pairing invite") }
            local = try origin(url)
            remote = try (payload["remote_url"] as? String).map { try origin($0, remote: true) }
            code = value; expected = hostID
        } else if let parts = URLComponents(string: text), parts.path == "/mobile", let fragment = parts.percentEncodedFragment,
                  let fields = URLComponents(string: "?" + fragment)?.queryItems,
                  let value = fields.first(where: { $0.name == "code" })?.value {
            var base = parts; base.path = ""; base.fragment = nil; base.query = nil
            local = try origin(fields.first(where: { $0.name == "local_url" })?.value ?? base.string ?? "")
            remote = try fields.first(where: { $0.name == "remote_url" })?.value.map { try origin($0, remote: true) }
            expected = fields.first(where: { $0.name == "host_id" })?.value
            code = value
        } else { throw HostError.message("Enter an eight-digit code") }
        return (local, remote, expected, code)
    }

    private func resolveInvitation(_ text: String) async throws -> String {
        let prefix = "cala://pair#"
        if text.hasPrefix(prefix) {
            guard let data = Data(base64Encoded: String(text.dropFirst(prefix.count))),
                  let invitation = String(data: data, encoding: .utf8), invitation.hasPrefix("{")
            else { throw HostError.message("Invalid or expired pairing invite") }
            return invitation
        }
        let digits = text.filter { !$0.isWhitespace && $0 != "-" && $0 != "–" }
        guard digits.utf8.count == 8, digits.utf8.allSatisfy({ (48...57).contains($0) }) else {
            return text
        }
        // Only lookup is repeatable. The host consumes the underlying invitation once.
        for service in pairServices {
            try Task.checkCancellation()
            guard let (data, response) = try? await send(service, path: "/v1/pair/resolve",
                                                         method: "POST", body: ["code": digits], timeout: 5) else { continue }
            switch response.statusCode {
            case 200: return String(decoding: data, as: UTF8.self)
            case 404: throw HostError.message("Code expired or not found")
            case 429: throw HostError.message("Too many attempts. Try again in a minute.")
            default: continue
            }
        }
        throw HostError.message("Cala Pair is unavailable. Try again.")
    }

    static func deviceModel(machine: String) -> String {
        if machine == "iPhone19,4" { return "iPhone Duo" }
        return machine.hasPrefix("iPad") ? "iPad" : "iPhone"
    }

    static let deviceModel: String = {
        #if targetEnvironment(simulator)
        let machine = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] ?? UIDevice.current.model
        #else
        var system = utsname()
        uname(&system)
        let machine = withUnsafeBytes(of: &system.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
        #endif
        return deviceModel(machine: machine)
    }()

    private func claim(_ text: String, name: String? = nil) async throws -> (PairingRecord, URL) {
        let invitation = try await resolveInvitation(text)
        let (local, remote, expected, code) = try parseInvitation(invitation)
        var relay: RelayOffer?
        if let json = try? JSONSerialization.jsonObject(with: Data(invitation.utf8)) as? [String: Any] {
            let payload = json["qr_payload"] as? [String: Any] ?? json
            if let offer = payload["relay"] {
                relay = try JSONDecoder().decode(RelayOffer.self, from: JSONSerialization.data(withJSONObject:offer))
            }
        }
        let url: URL, id: String
        do {
            (url,id) = try await locate(local:local,remote:remote,relay:relay,expected:expected)
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            throw HostError.message("Cannot reach the computer. Check your network.")
        }
        let (data, response) = try await send(url, path: "/v1/pairing/claim", method: "POST", body: ["code": code, "device_name": name ?? Self.deviceModel])
        if response.statusCode == 401 { throw HostError.message("Invalid or expired pairing invite") }
        guard response.statusCode == 200, let result = try JSONSerialization.jsonObject(with: data) as? [String: Any], let token = result["token"] as? String, let deviceID = result["device_id"] as? String else { throw HostError.message("Connection failed") }
        return (PairingRecord(hostID: id, localURL: local, remoteURL: remote, deviceID: deviceID,
                              token: token, relay: relay, subject: result["subject"] as? String), url)
    }

    // The Core introduces this device but never receives the token from the destination.
    // Keep the original pairing as the stable workspace and cache namespace.
    private func discover(_ data: Data, at url: URL, primary: PairingRecord) throws {
        guard var root = savedPairing(), root.deviceID == primary.deviceID,
              let listing = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let targets = listing["targets"] as? [[String: Any]] else { return }
        let allowed = Set(targets.compactMap { $0["host_id"] as? String })
        let changed = root.subject != listing["subject"] as? String
        let saved = changed ? [] : (root.peers ?? []).filter { allowed.contains($0.hostID) }
        if changed || (saved.count != root.peers?.count && root.peers != nil) {
            if changed {
                nextIntroduction.removeAll()
                directEndpoints.removeAll()
                root.subject = listing["subject"] as? String
            }
            root.peers = saved
            try save(root)
        }
        for target in targets {
            guard let id = target["host_id"] as? String, id.count == 32, id.allSatisfy({ $0.isHexDigit }),
                  target["available"] as? Bool == true, target["via"] == nil, !saved.contains(where: { $0.hostID == id }),
                  nextIntroduction[id, default: .distantPast] <= Date() else { continue }
            nextIntroduction[id] = Date().addingTimeInterval(90)
            let name = target["name"] as? String
            Task { try? await introduce(id, name: name, at: url, primary: primary) }
        }
    }

    private func introduce(_ id: String, name: String?, at url: URL, primary: PairingRecord) async throws {
        let path = "/v1/workspace/v2/hosts/\(id)/mesh/introduce"
        let (data, response) = try await send(url, path: path, method: "POST", body: [:] as [String: String],
                                               token: primary.token, key: UUID().uuidString)
        guard response.statusCode == 200 else { return }
        let text = String(decoding: data, as: UTF8.self)
        guard try parseInvitation(text).2 == id else { return }
        var (peer, endpoint) = try await claim(text)
        guard var root = savedPairing(), root.deviceID == primary.deviceID,
              let subject = peer.subject, subject == (root.subject ?? "\(root.hostID).\(root.deviceID)") else { return }
        peer.name = name
        root.peers = (root.peers ?? []).filter { $0.hostID != id } + [peer]
        try save(root)
        directEndpoints[id] = endpoint
    }

    private func direct(_ peer: PairingRecord) async throws -> URL {
        if let url = directEndpoints[peer.hostID] { return url }
        let url = try await selectEndpoint(peer)
        directEndpoints[peer.hostID] = url
        return url
    }

    private func reply(_ data: Data, status: Int, mime: String? = nil) -> [String: Any] {
        ["status": status, "mime": mime ?? "application/json", "data": data.base64EncodedString()]
    }

    private func probe(_ peer: PairingRecord) async -> Int {
        guard let base = try? await direct(peer) else { return 0 }
        do {
            let (_, response) = try await send(base, path: "/v1/mesh/identity", token: peer.token, timeout: 3)
            return response.statusCode
        } catch {
            if directEndpoints[peer.hostID] == base {
                directEndpoints[peer.hostID] = nil
                channels[base] = nil
            }
            return 0
        }
    }

    private func offlineDirectory(_ primary: PairingRecord) async throws -> [String: Any] {
        // Probe independently, but keep the same device order across reconnects.
        let peers = primary.peers ?? []
        let statuses = await withTaskGroup(of: (Int, Int).self) { group in
            for (index, peer) in peers.enumerated() {
                group.addTask { (index, await self.probe(peer)) }
            }
            var results = Array(repeating: 0, count: peers.count)
            for await (index, status) in group { results[index] = status }
            return results
        }
        let targets: [[String: Any]] = zip(peers, statuses).compactMap { peer, status in
            if status == 401 || status == 403 { return nil }
            return ["host_id": peer.hostID, "name": peer.name ?? peer.hostID, "available": status == 200]
        }
        guard targets.contains(where: { $0["available"] as? Bool == true }) else {
            throw HostError.message("暂时无法连接 Cala 主机")
        }
        let listing: [String: Any] = ["host_id": primary.hostID, "personal": true, "available": false, "targets": targets]
        return reply(try JSONSerialization.data(withJSONObject: listing), status: 200)
    }

    private func request(_ body: [String: Any], path: String, primary: PairingRecord) async throws -> [String: Any] {
        let method = body["method"] as? String ?? "GET"
        let key = body["key"] as? String
        let prefix = "/v1/workspace/v2/hosts/"
        if path.hasPrefix(prefix) {
            let parts = path.dropFirst(prefix.count).split(separator: "/", maxSplits: 1)
            if parts.count == 2, let peer = primary.peers?.first(where: { $0.hostID == parts[0] }),
               let base = try? await direct(peer) {
                do {
                    let (data, response) = try await send(base, path: "/v1/" + parts[1], method: method,
                                                           body: body["body"], token: peer.token, key: key)
                    // A target losing its grant must never sign the phone out of the entry Core.
                    let status = response.statusCode == 401 ? 403 : response.statusCode
                    return reply(data, status: status, mime: response.mimeType)
                } catch {
                    channels[base] = nil
                    directEndpoints[peer.hostID] = nil
                    if method != "GET" { throw error }
                }
            }
        }
        let url = try await connectedEndpoint(primary)
        let timeout: TimeInterval = path.hasSuffix("/race-criteria") ? 180 : (path.hasPrefix("/v1/pairing/code") ? 60 : (path == "/v1/workspace/v2" ? 5 : 15))
        let (data, response) = try await send(url, path: path, method: method, body: body["body"],
                                              token: primary.token, key: key, timeout: timeout)
        if response.statusCode == 401 && savedPairing()?.deviceID == primary.deviceID {
            SecItemDelete(self.key as CFDictionary); self.record = nil; reconnect()
        } else if path == "/v1/workspace/v2", response.statusCode == 200 {
            try discover(data, at: url, primary: primary)
        }
        return reply(data, status: response.statusCode, mime: response.value(forHTTPHeaderField: "Content-Type"))
    }

    func handle(_ body: [String: Any]) async throws -> [String: Any] {
        if body["op"] as? String == "pair" {
            let (value, url) = try await claim(body["invitation"] as? String ?? "", name: body["deviceName"] as? String)
            try save(value)
            nextIntroduction.removeAll()
            reconnect()
            endpoint = url
            return ["scope": cacheScope, "status": 200, "mime": "application/json", "data": Data("{}".utf8).base64EncodedString()]
        }
        guard body["op"] as? String == "request", let record, let path = body["path"] as? String, path.hasPrefix("/v1/") else { throw HostError.message("请先配对 Cala 主机") }
        do {
            return try await request(body, path: path, primary: record)
        } catch {
            // Losing the entry Core must not cancel active reads/writes to other Cores.
            if let endpoint { channels[endpoint] = nil }
            endpoint = nil
            // A direct grant may have been saved by another window since this
            // bridge opened. Use it for both the directory and subsequent calls.
            if path == "/v1/workspace/v2", let current = savedPairing(),
               current.deviceID == record.deviceID, current.hostID == record.hostID,
               !(current.peers ?? []).isEmpty {
                self.record = current
                return try await offlineDirectory(current)
            }
            throw error
        }
    }
}
