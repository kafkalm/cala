import Foundation
import CryptoKit
import Security
import Network
import UIKit

struct PairingRecord: Codable {
    let hostID: String
    var localURL: URL
    var remoteURL: URL?
    let deviceID: String
    let token: String
    var relay: RelayOffer?
    var subject: String?
    var name: String?
    var peers: [PairingRecord]?
}

struct Pairings: Codable {
    let scope: String
    var hosts: [PairingRecord]

    var all: [PairingRecord] { hosts + hosts.flatMap { $0.peers ?? [] } }

    mutating func remove(_ deviceID: String) {
        hosts.removeAll { $0.deviceID == deviceID }
        for i in hosts.indices { hosts[i].peers?.removeAll { $0.deviceID == deviceID } }
    }

    static func decode(_ data: Data) throws -> Pairings {
        let decoder = JSONDecoder()
        if let saved = try? decoder.decode(Self.self, from: data) { return saved }
        // Migrate both single-host and nested Keychain records in place.
        struct Legacy: Decodable { let additional: [PairingRecord]? }
        let old = try decoder.decode(PairingRecord.self, from: data)
        let others = try decoder.decode(Legacy.self, from: data).additional ?? []
        let scope = try JSONEncoder().encode([old.hostID, old.deviceID]).base64EncodedString()
        return Self(scope: scope, hosts: [old] + others)
    }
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
    private var pairings: Pairings?
    private let pairServices: [URL]
    private var channels: [URL: MeshChannel] = [:]
    private var directEndpoints: [String: URL] = [:]
    private var table: CalaMesh.Table?
    private var failed = Set<String>()
    private var nextIntroduction: [String: Date] = [:]
    private var cellular = false
    private let monitor = NWPathMonitor()
    private let delegate = NoRedirect()
    private lazy var session = URLSession(configuration: .ephemeral, delegate: delegate, delegateQueue: nil)
    private let key: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "now.cala.mobile", kSecAttrAccount as String: "paired-host"]
    var paired: Bool { pairings != nil }
    var cacheScope: String { pairings?.scope ?? "" }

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
        pairings = savedPairing()
        observeNetwork()
    }

    private func savedPairing() -> Pairings? {
        var query = key
        query[kSecReturnData as String] = true
        var data: CFTypeRef?
        if SecItemCopyMatching(query as CFDictionary, &data) == errSecSuccess, let data = data as? Data {
            return try? Pairings.decode(data)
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
        for url in directEndpoints.values { channels[url] = nil }
        failed.removeAll()
        directEndpoints.removeAll()
    }

    private func save(_ value: Pairings) throws {
        if value.hosts.isEmpty {
            SecItemDelete(key as CFDictionary)
            pairings = nil
            table = nil
            reconnect()
            return
        }
        let data = try JSONEncoder().encode(value)
        var status = SecItemUpdate(key as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecItemNotFound {
            var item = key
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(item as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw HostError.message("无法保存配对：\(status)") }
        pairings = value
    }

    private func send(_ base: URL, path: String, method: String = "GET", body: Any? = nil, token: String? = nil, key: String? = nil, timeout: TimeInterval = 15, releaseProof: String? = nil) async throws -> (Data, HTTPURLResponse) {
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
        if let releaseProof { request.setValue(releaseProof, forHTTPHeaderField: "Cala-Release-Proof") }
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
        let paths = try CalaMesh.paths(cellular: cellular, tunnel: remote != nil, relay: relay != nil)
        for candidate in paths {
            let path: URL?
            switch candidate {
            case .lan: path = local
            case .tunnel: path = remote
            case .relay: path = nil
            }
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

    private func origin(_ text: String, remote: Bool = false) throws -> URL {
        guard let url = URL(string: text), let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.host != nil, parts.user == nil, parts.password == nil,
              remote ? parts.scheme == "https" : ["http", "https"].contains(parts.scheme ?? "") else { throw HostError.message("Invalid or expired pairing invite") }
        return url
    }

    func parseInvitation(_ text: String) throws -> (URL, URL?, String?, String) {
        let local: URL, remote: URL?, expected: String?, code: String
        if text.trimmingCharacters(in: .whitespacesAndNewlines).hasPrefix("{") {
            guard let invite = try? CalaMesh.invitation(text) else {
                throw HostError.message("Invalid or expired pairing invite")
            }
            return (invite.local, invite.remote, invite.host, invite.code)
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
        // Raw QR payloads and legacy /mobile links do not use Cala Pair.
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.hasPrefix("{") || URLComponents(string: trimmed)?.path == "/mobile" { return trimmed }
        let input = try CalaMesh.resolve(trimmed)
        if let invitation = input.invitation { return invitation }
        guard let digits = input.lookup else { throw HostError.message(input.error ?? "Enter an eight-digit code") }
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

    private func claim(_ text: String, name: String? = nil, existing: [PairingRecord] = []) async throws -> (PairingRecord, URL) {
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
        // Only reuse a credential on an enrolled address or pinned channel.
        // A new address must prove the invitation before it can replace a pairing.
        if var paired = existing.first(where: { $0.hostID == id }),
           paired.relay?.certificate == relay?.certificate,
           relay != nil || (paired.localURL == local && paired.remoteURL == remote) {
            let (_, status) = try await send(url, path: "/v1/pairing/grants/\(paired.deviceID)", token: paired.token)
            if status.statusCode == 200 {
                paired.localURL = local
                paired.remoteURL = remote
                paired.relay = relay
                return (paired, url)
            }
            if ![401, 410].contains(status.statusCode) { throw HostError.message("Connection failed") }
        }
        let (data, response) = try await send(url, path: "/v1/pairing/claim", method: "POST", body: ["code": code, "device_name": name ?? Self.deviceModel])
        if response.statusCode == 401 { throw HostError.message("Invalid or expired pairing invite") }
        guard response.statusCode == 200, let result = try JSONSerialization.jsonObject(with: data) as? [String: Any], let token = result["token"] as? String, let deviceID = result["device_id"] as? String else { throw HostError.message("Connection failed") }
        return (PairingRecord(hostID: id, localURL: local, remoteURL: remote, deviceID: deviceID,
                              token: token, relay: relay, subject: result["subject"] as? String), url)
    }

    // Each issuing computer owns only the grants it introduced. The
    // credential itself is obtained directly from the destination.
    private func introduce(_ id: String, name: String?, at url: URL, source: PairingRecord) async throws {
        let path = "/v1/workspace/v2/hosts/\(id)/mesh/introduce"
        let (data, response) = try await send(url, path: path, method: "POST", body: [:] as [String: String],
                                               token: source.token, key: UUID().uuidString)
        guard response.statusCode == 200 else { return }
        let text = String(decoding: data, as: UTF8.self)
        guard try parseInvitation(text).2 == id else { return }
        var (peer, endpoint) = try await claim(text)
        guard var saved = savedPairing(), let i = saved.hosts.firstIndex(where: { $0.deviceID == source.deviceID }),
              !saved.all.contains(where: { $0.hostID == id }),
              let subject = peer.subject, subject == (saved.hosts[i].subject ?? "\(source.hostID).\(source.deviceID)") else {
            await releaseGrant(peer, at: endpoint)
            return
        }
        peer.name = name
        saved.hosts[i].peers = (saved.hosts[i].peers ?? []) + [peer]
        try save(saved)
        directEndpoints[id] = endpoint
    }

    private func releaseGrant(_ peer: PairingRecord, at url: URL) async {
        let proof = SHA256.hash(data: Data(peer.token.utf8)).map { String(format: "%02x", $0) }.joined()
        _ = try? await send(url, path: "/v1/pairing/grants/\(peer.deviceID)", method: "DELETE",
                            timeout: 3, releaseProof: proof)
    }

    private func direct(_ peer: PairingRecord) async throws -> URL {
        if let url = directEndpoints[peer.hostID] { return url }
        let url = try await selectEndpoint(peer)
        directEndpoints[peer.hostID] = url
        return url
    }

    private func disconnect(_ id: String, at url: URL) {
        guard directEndpoints[id] == url else { return }
        directEndpoints[id] = nil
        channels[url] = nil
    }

    private func reply(_ data: Data, status: Int, mime: String? = nil) -> [String: Any] {
        ["status": status, "mime": mime ?? "application/json", "data": data.base64EncodedString()]
    }

    private func revoke(_ peer: PairingRecord) throws {
        guard var saved = savedPairing(), saved.scope == cacheScope else { return }
        saved.remove(peer.deviceID)
        try save(saved)
        table = nil
        if let url = directEndpoints[peer.hostID] { disconnect(peer.hostID, at: url) }
    }

    private func probe(_ peer: PairingRecord) async -> (Data?, Int) {
        guard let url = try? await direct(peer) else { return (nil, 0) }
        do {
            let (data, response) = try await send(url, path: "/v1/workspace/v2", token: peer.token, timeout: 5)
            guard response.statusCode == 200 else { return (nil, response.statusCode) }
            let info = try JSONSerialization.jsonObject(with: data) as? [String: Any]
            guard info?["host_id"] as? String == peer.hostID else { return (nil, 0) }
            return (data, 200)
        } catch {
            disconnect(peer.hostID, at: url)
            return (nil, 0)
        }
    }

    private func directory(_ start: Pairings) async throws -> [String: Any] {
        let probes = await withTaskGroup(of: (String, Data?, Int).self) { group in
            for peer in start.all {
                group.addTask {
                    let (data, status) = await self.probe(peer)
                    return (peer.deviceID, data, status)
                }
            }
            var results = [String: (Data?, Int)]()
            for await (id, data, status) in group { results[id] = (data, status) }
            return results
        }
        // A different window may have completed a pairing while the probes ran.
        guard var saved = savedPairing(), saved.scope == start.scope else { throw HostError.message("Pairing changed") }
        var dirty = false
        var entries = [[String: Any]]()
        for peer in start.all where probes[peer.deviceID]?.1 == 401 {
            saved.remove(peer.deviceID)
            dirty = true
        }
        if saved.hosts.isEmpty {
            try save(saved)
            return reply(Data(), status: 401)
        }
        func offline(_ host: PairingRecord, introduced: Bool) -> [String: Any] {
            ["host_id":host.hostID, "name":host.name ?? host.hostID, "available":false,
             "introduced":introduced, "personal":host.subject != nil, "targets":[]]
        }
        for i in saved.hosts.indices {
            var host = saved.hosts[i]
            guard let data = probes[host.deviceID]?.0 else {
                entries.append(offline(host, introduced: false))
                continue
            }
            let peers = host.peers ?? []
            let update = try CalaMesh.discover(data, subject: host.subject, saved: peers.map(\.hostID))
            guard let info = try JSONSerialization.jsonObject(with: Data(update.listing.utf8)) as? [String: Any] else { continue }
            entries.append(info)
            let name = info["name"] as? String
            if update.changed || update.keep.count != peers.count || host.name != name {
                host.name = name
                host.subject = update.subject
                host.peers = peers.filter { update.keep.contains($0.hostID) }
                saved.hosts[i] = host
                dirty = true
            }
            guard let url = directEndpoints[host.hostID] else { continue }
            for target in update.introduce {
                let id = target.host_id
                guard !saved.all.contains(where: { $0.hostID == id }),
                      nextIntroduction[id, default: .distantPast] <= Date() else { continue }
                nextIntroduction[id] = Date().addingTimeInterval(90)
                Task { try? await introduce(id, name: target.name, at: url, source: host) }
            }
        }
        for peer in saved.hosts.flatMap({ $0.peers ?? [] }) {
            // Introduced grants can forward authorized requests too, but cannot
            // outlive their issuer or recursively enroll additional credentials.
            if let data = probes[peer.deviceID]?.0, var info = try JSONSerialization.jsonObject(with: data) as? [String: Any] {
                info["introduced"] = true
                entries.append(info)
            } else if probes[peer.deviceID]?.1 != 403 {
                entries.append(offline(peer, introduced: true))
            }
        }
        if dirty { try save(saved) } else { pairings = saved }
        let known = Set(saved.all.map(\.hostID))
        for (id, url) in directEndpoints where !known.contains(id) { disconnect(id, at: url) }
        guard let merged = try? CalaMesh.merge(entries) else { throw HostError.message("暂时无法连接 Cala 主机") }
        table = merged
        failed.removeAll()
        return reply(Data(merged.listing.utf8), status: 200)
    }

    private func request(_ body: [String: Any], path: String, saved: Pairings) async throws -> [String: Any] {
        let method = body["method"] as? String ?? "GET"
        let key = body["key"] as? String
        if path == "/v1/workspace/v2", method == "GET" { return try await directory(saved) }
        if table == nil && (saved.hosts.count > 1 || path.hasPrefix("/v1/workspace/v2/hosts/")) {
            let response = try await directory(saved)
            if !paired { return response }
        }
        let fallback = saved.hosts.count == 1 ? saved.hosts[0].hostID : ""
        let routes = try CalaMesh.plan(path, table: table, fallback: fallback, failed: failed)
        for (index, route) in routes.enumerated() {
            guard let peer = pairings?.all.first(where: { $0.hostID == route.host }) else { continue }
            let more = index + 1 < routes.count
            var endpoint = directEndpoints[route.host]
            var sent = false
            do {
                let base = try await direct(peer)
                // Check a cached link before a non-repeatable operation with a
                // backup. Only pre-dispatch failures may switch a write.
                if more && endpoint != nil && method != "GET" {
                    guard try await identity(base) == peer.hostID else {
                        throw HostError.message("无法识别 Cala 主机")
                    }
                }
                endpoint = base
                sent = true
                let timeout: TimeInterval = route.path.hasSuffix("/race-criteria") ? 180 : (route.path.hasPrefix("/v1/pairing/code") ? 60 : 15)
                let (data, response) = try await send(base, path: route.path, method: method, body: body["body"],
                                                       token: peer.token, key: key, timeout: timeout)
                let status = response.statusCode
                if status == 401 {
                    try revoke(peer)
                    return reply(data, status: paired ? 403 : 401)
                }
                if more, status >= 500, try CalaMesh.retry(method, sent: true, status: status) {
                    failed.insert(route.host)
                    continue
                }
                return reply(data, status: status, mime: response.value(forHTTPHeaderField: "Content-Type"))
            } catch {
                try Task.checkCancellation()
                if let endpoint { disconnect(route.host, at: endpoint) }
                failed.insert(route.host)
                guard more, try CalaMesh.retry(method, sent: sent) else { throw error }
            }
        }
        throw HostError.message("暂时无法连接 Cala 主机")
    }

    func handle(_ body: [String: Any]) async throws -> [String: Any] {
        let op = body["op"] as? String
        if let scope = body["scope"] as? String, scope != cacheScope { throw HostError.message("Pairing changed") }
        if op == "pair" || op == "addHost" {
            let previous = op == "addHost" ? savedPairing() : nil
            let (value, url) = try await claim(body["invitation"] as? String ?? "",
                                               name: body["deviceName"] as? String, existing: previous?.hosts ?? [])
            var saved = Pairings(scope: UUID().uuidString, hosts: [])
            if let previous {
                guard let current = savedPairing(), current.scope == previous.scope else {
                    throw HostError.message("Pairing changed")
                }
                saved = current
            } else {
                nextIntroduction.removeAll()
                reconnect()
            }
            let replaced = saved.all.filter { $0.hostID == value.hostID && $0.deviceID != value.deviceID }
            for i in saved.hosts.indices { saved.hosts[i].peers?.removeAll { $0.hostID == value.hostID } }
            saved.hosts.removeAll { $0.hostID == value.hostID }
            saved.hosts.append(value)
            try save(saved)
            table = nil
            let old = directEndpoints.updateValue(url, forKey: value.hostID)
            if let old, old != url { channels[old] = nil }
            for peer in replaced { await releaseGrant(peer, at: url) }
            var result = reply(Data("{}".utf8), status: 200)
            result["scope"] = cacheScope
            return result
        }
        guard op == "request", let pairings, let path = body["path"] as? String, path.hasPrefix("/v1/") else {
            throw HostError.message("请先配对 Cala 主机")
        }
        return try await request(body, path: path, saved: pairings)
    }
}
